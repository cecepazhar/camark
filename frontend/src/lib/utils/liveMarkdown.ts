import {
  EditorView,
  ViewPlugin,
  WidgetType,
  type ViewUpdate,
  Decoration,
  type DecorationSet,
} from '@codemirror/view';
import { EditorState, RangeSetBuilder, StateField } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { marked } from 'marked';
import DOMPurify from 'dompurify';

const TABLE_HTML_CACHE_MAX = 200;
const tableHtmlCache = new Map<string, string>();

function escapeTableSource(src: string): string {
  return src.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/**
 * Renders a GFM table's raw source to sanitized table HTML for the Live Smart
 * block widget. Cached by source so re-decoration (cursor moves) is cheap.
 */
export function renderLiveTableHtml(source: string): string {
  const cached = tableHtmlCache.get(source);
  if (cached !== undefined) return cached;

  let html: string;
  try {
    const parsed = marked.parse(source, { gfm: true, async: false, breaks: false });
    const raw = typeof parsed === 'string' ? parsed : '';
    html = DOMPurify.sanitize(raw, { ADD_ATTR: ['align'] });
  } catch {
    // Never leave the table invisible: fall back to escaped source text.
    html = `<pre class="cm-live-table-fallback">${escapeTableSource(source)}</pre>`;
  }

  if (tableHtmlCache.size >= TABLE_HTML_CACHE_MAX) tableHtmlCache.clear();
  tableHtmlCache.set(source, html);
  return html;
}

/**
 * Read-only block widget that displays a rendered GFM table in Live Smart mode.
 * `eq` compares the source so unchanged tables keep the same DOM node.
 */
export class LiveTableWidget extends WidgetType {
  constructor(
    readonly source: string,
    readonly html: string
  ) {
    super();
  }

  eq(other: LiveTableWidget): boolean {
    return other.source === this.source && other.html === this.html;
  }

  get estimatedHeight(): number {
    return 120;
  }

  toDOM(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'cm-live-table';
    wrap.setAttribute('contenteditable', 'false');
    wrap.innerHTML = this.html;
    return wrap;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

interface LiveTableRange {
  from: number;
  to: number;
  source: string;
  html: string;
}

/**
 * Lezer `Table` nodes covering whole lines (block replace decorations must
 * start at a line start and end at a line end).
 */
function collectLiveTables(state: EditorState): LiveTableRange[] {
  const doc = state.doc;
  const tables: LiveTableRange[] = [];
  const tree = syntaxTree(state);
  if (!tree) return tables;

  tree.iterate({
    enter: (node) => {
      if (node.name !== 'Table') return;
      const from = doc.lineAt(node.from).from;
      const to = doc.lineAt(Math.min(node.to, doc.length)).to;
      const source = doc.sliceString(from, to);
      const html = renderLiveTableHtml(source);
      if (html) tables.push({ from, to, source, html });
      // Never descend into table internals.
      return false;
    },
  });
  return tables;
}

function buildTableDecorations(
  tables: LiveTableRange[],
  selection: { from: number; to: number }
): DecorationSet {
  const ranges: Array<ReturnType<Decoration['range']>> = [];
  for (const table of tables) {
    // Selection inside the table -> keep the raw pipe source editable.
    if (selection.from <= table.to && selection.to >= table.from) continue;
    ranges.push(
      Decoration.replace({
        widget: new LiveTableWidget(table.source, table.html),
        block: true,
      }).range(table.from, table.to)
    );
  }
  return Decoration.set(ranges, true);
}

interface LiveTableState {
  tree: ReturnType<typeof syntaxTree> | null;
  tables: LiveTableRange[];
  deco: DecorationSet;
}

/**
 * Block decorations (rendered tables) cannot be provided by a ViewPlugin —
 * CodeMirror throws for plugin-specified block effects. They are delivered via
 * a StateField instead: the table scan is cached per parse tree, and only the
 * selection filter re-runs when the cursor moves.
 */
export const liveTableField = StateField.define<LiveTableState>({
  create(state) {
    const tables = collectLiveTables(state);
    return {
      tree: syntaxTree(state),
      tables,
      deco: buildTableDecorations(tables, state.selection.main),
    };
  },
  update(value, tr) {
    const tree = syntaxTree(tr.state);
    if (!tr.docChanged && !tr.selection && tree === value.tree) return value;

    const needsRescan = tr.docChanged || tree !== value.tree;
    const tables = needsRescan ? collectLiveTables(tr.state) : value.tables;
    return {
      tree,
      tables,
      deco: buildTableDecorations(tables, tr.state.selection.main),
    };
  },
  provide: (field) => EditorView.decorations.from(field, (value) => value.deco),
});

/** Live Smart mode extensions: rendered tables + inline markdown decorations. */
export function liveMarkdownExtensions() {
  return [liveTableField, createLiveMarkdownPlugin()];
}

export function createLiveMarkdownPlugin() {
  const tokenHiddenDeco = Decoration.mark({ class: 'cm-live-token-hidden' });
  const tokenActiveDeco = Decoration.mark({ class: 'cm-live-token-active' });
  const boldDeco = Decoration.mark({ class: 'cm-live-bold' });
  const italicDeco = Decoration.mark({ class: 'cm-live-italic' });
  const codeDeco = Decoration.mark({ class: 'cm-live-inlinecode' });
  const strikeDeco = Decoration.mark({ class: 'cm-live-strike' });
  const listMarkDeco = Decoration.mark({ class: 'cm-live-listmark' });
  const linkDeco = Decoration.mark({ class: 'cm-live-link' });

  const h1Deco = Decoration.line({ class: 'cm-live-h1' });
  const h2Deco = Decoration.line({ class: 'cm-live-h2' });
  const h3Deco = Decoration.line({ class: 'cm-live-h3' });
  const h4Deco = Decoration.line({ class: 'cm-live-h4' });
  const h5Deco = Decoration.line({ class: 'cm-live-h5' });
  const h6Deco = Decoration.line({ class: 'cm-live-h6' });
  const quoteDeco = Decoration.line({ class: 'cm-live-quote' });
  const hrDeco = Decoration.line({ class: 'cm-live-hr' });
  const codeBlockLineDeco = Decoration.line({ class: 'cm-live-codeblock' });
  const asciiLineDeco = Decoration.line({ class: 'cm-live-ascii' });
  const listItemDeco = Decoration.line({ class: 'cm-live-list-item' });
  const listItemIndent1Deco = Decoration.line({ class: 'cm-live-list-item-indent-1' });
  const listItemIndent2Deco = Decoration.line({ class: 'cm-live-list-item-indent-2' });
  const bulletGlyphDeco = Decoration.mark({ class: 'cm-live-bullet' });
  const BOX_REGEX = /[\u2500-\u257F\u2580-\u259F┌─┐│└┘├┤┬┴┼═║╔╗╚╝╠╣╦╩╬▲▼◀▶]/;

  function computeDecos(view: EditorView): DecorationSet {
    const doc = view.state.doc;
    const builder = new RangeSetBuilder<Decoration>();
    const tree = syntaxTree(view.state);
    const sel = view.state.selection.main;
    const cursorFrom = sel.from;
    const cursorTo = sel.to;

    const items: Array<{
      from: number;
      to: number;
      deco: Decoration;
      isLine: boolean;
    }> = [];

    // Only decorate what is on screen: keeps typing fast in very long documents.
    if (tree) for (const vr of view.visibleRanges) {
      tree.iterate({
        from: vr.from,
        to: vr.to,
        enter: (node) => {
          if (node.from >= doc.length) return;
          const nodeTo = Math.min(node.to, doc.length);
          const isCursorInside = cursorFrom >= node.from && cursorTo <= nodeTo;

          // GFM tables are rendered by `liveTableField` (block widgets cannot
          // be supplied via a ViewPlugin). Skip their internals here so no
          // inline marks end up inside a replaced block.
          if (node.name === 'Table') return false;

          // Headings lines
          if (node.name === 'ATXHeading1') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: h1Deco, isLine: true });
          } else if (node.name === 'ATXHeading2') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: h2Deco, isLine: true });
          } else if (node.name === 'ATXHeading3') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: h3Deco, isLine: true });
          } else if (node.name === 'ATXHeading4') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: h4Deco, isLine: true });
          } else if (node.name === 'ATXHeading5') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: h5Deco, isLine: true });
          } else if (node.name === 'ATXHeading6') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: h6Deco, isLine: true });
          } else if (node.name === 'Blockquote') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: quoteDeco, isLine: true });
          } else if (node.name === 'HorizontalRule') {
            const lineStart = doc.lineAt(node.from).from;
            items.push({ from: lineStart, to: lineStart, deco: hrDeco, isLine: true });
          } else if (node.name === 'FencedCode') {
            const startLine = doc.lineAt(node.from).number;
            const endLine = doc.lineAt(nodeTo).number;
            for (let l = startLine; l <= endLine; l++) {
              const lineStart = doc.line(l).from;
              items.push({ from: lineStart, to: lineStart, deco: codeBlockLineDeco, isLine: true });
            }
          } else if (node.name === 'ListItem') {
            const line = doc.lineAt(node.from);
            const lineStart = line.from;
            const leading = line.text.match(/^\s*/)?.[0] || '';
            const indent = leading.replace(/\t/g, '  ').length;
            let deco = listItemDeco;
            if (indent >= 4) {
              deco = listItemIndent2Deco;
            } else if (indent >= 2) {
              deco = listItemIndent1Deco;
            }
            items.push({ from: lineStart, to: lineStart, deco, isLine: true });
          }

          // Header mark and Quote mark: reveal only when the cursor actually
          // intersects the marker (not the whole heading line).
          if (node.name === 'HeaderMark' || node.name === 'QuoteMark') {
            const nextChar = view.state.sliceDoc(nodeTo, nodeTo + 1);
            const to = nextChar === ' ' ? nodeTo + 1 : nodeTo;
            items.push({
              from: node.from,
              to: Math.min(to, doc.length),
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
          }

          // List markers (- , * , 1. )
          if (node.name === 'ListMark') {
            const markText = view.state.sliceDoc(node.from, nodeTo);
            const isBullet = markText.includes('*') || markText.includes('-');
            if (isBullet && !isCursorInside) {
              items.push({
                from: node.from,
                to: nodeTo,
                deco: bulletGlyphDeco,
                isLine: false,
              });
            } else {
              items.push({
                from: node.from,
                to: nodeTo,
                deco: listMarkDeco,
                isLine: false,
              });
            }
          }

          // Links: keep the label, hide the [ ](url) glue unless the cursor is
          // inside the link (then the raw syntax is shown for editing).
          if (node.name === 'Link' && nodeTo - node.from > 4) {
            if (!isCursorInside) {
              const raw = view.state.sliceDoc(node.from, nodeTo);
              const glueStart = raw.lastIndexOf('](');
              if (glueStart > 0 && raw.endsWith(')')) {
                const labelFrom = node.from + 1;
                const labelTo = node.from + glueStart;
                items.push({
                  from: node.from,
                  to: labelFrom,
                  deco: tokenHiddenDeco,
                  isLine: false,
                });
                if (labelTo > labelFrom) {
                  items.push({
                    from: labelFrom,
                    to: labelTo,
                    deco: linkDeco,
                    isLine: false,
                  });
                }
                items.push({
                  from: labelTo,
                  to: nodeTo,
                  deco: tokenHiddenDeco,
                  isLine: false,
                });
              } else {
                items.push({
                  from: node.from,
                  to: nodeTo,
                  deco: linkDeco,
                  isLine: false,
                });
              }
            }
          }

          // Inline styling: hide delimiters and apply rich text
          if (node.name === 'StrongEmphasis' && nodeTo - node.from >= 4) {
            items.push({
              from: node.from,
              to: node.from + 2,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
            items.push({
              from: node.from + 2,
              to: nodeTo - 2,
              deco: boldDeco,
              isLine: false,
            });
            items.push({
              from: nodeTo - 2,
              to: nodeTo,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
          } else if (node.name === 'Emphasis' && nodeTo - node.from >= 2) {
            items.push({
              from: node.from,
              to: node.from + 1,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
            items.push({
              from: node.from + 1,
              to: nodeTo - 1,
              deco: italicDeco,
              isLine: false,
            });
            items.push({
              from: nodeTo - 1,
              to: nodeTo,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
          } else if (node.name === 'InlineCode' && nodeTo - node.from >= 2) {
            items.push({
              from: node.from,
              to: node.from + 1,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
            items.push({
              from: node.from + 1,
              to: nodeTo - 1,
              deco: codeDeco,
              isLine: false,
            });
            items.push({
              from: nodeTo - 1,
              to: nodeTo,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
          } else if (node.name === 'Strikethrough' && nodeTo - node.from >= 4) {
            items.push({
              from: node.from,
              to: node.from + 2,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
            items.push({
              from: node.from + 2,
              to: nodeTo - 2,
              deco: strikeDeco,
              isLine: false,
            });
            items.push({
              from: nodeTo - 2,
              to: nodeTo,
              deco: isCursorInside ? tokenActiveDeco : tokenHiddenDeco,
              isLine: false,
            });
          }
        },
      });
    }

    // Detect lines containing ASCII diagram box-drawing characters
    for (let i = 1; i <= doc.lines; i++) {
      const line = doc.line(i);
      if (BOX_REGEX.test(line.text)) {
        items.push({ from: line.from, to: line.from, deco: asciiLineDeco, isLine: true });
      }
    }

    // Sort order:
    // 1. `from` ascending
    // 2. Line decorations before mark decorations at the same `from`
    // 3. `to` ascending
    items.sort((a, b) => {
      if (a.from !== b.from) return a.from - b.from;
      if (a.isLine !== b.isLine) return a.isLine ? -1 : 1;
      return a.to - b.to;
    });

    const seenLines = new Set<number>();
    for (const it of items) {
      if (it.from < 0 || it.to > doc.length || it.from > it.to) continue;
      if (it.isLine) {
        if (seenLines.has(it.from)) continue;
        seenLines.add(it.from);
      }
      try {
        builder.add(it.from, it.to, it.deco);
      } catch {
        // Safe guard against out-of-order edges
      }
    }

    try {
      return builder.finish();
    } catch {
      return Decoration.none;
    }
  }

  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = computeDecos(view);
      }
      update(update: ViewUpdate) {
        if (
          update.docChanged ||
          update.viewportChanged ||
          update.selectionSet ||
          update.focusChanged
        ) {
          this.decorations = computeDecos(update.view);
        }
      }
    },
    {
      decorations: (v) => v.decorations,
    }
  );
}
