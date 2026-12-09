import { describe, it, expect } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { renderLiveTableHtml, LiveTableWidget, liveMarkdownExtensions } from './liveMarkdown';

describe('Live Smart GFM table widget', () => {
  it('renders a pipe table to sanitized table HTML', () => {
    const html = renderLiveTableHtml('| Komponen | Status |\n| :--- | ---: |\n| UI Shell | Elevated |');
    expect(html).toContain('<table>');
    expect(html).toContain('<th');
    expect(html).toContain('Komponen');
    expect(html).toContain('<td');
    expect(html).toContain('UI Shell');
  });

  it('sanitizes embedded markup instead of injecting it', () => {
    const html = renderLiveTableHtml('| A |\n| --- |\n| <script>alert(1)</script> |');
    expect(html).not.toContain('<script');
    expect(html.toLowerCase()).not.toContain('onerror=');
  });

  it('widget equality is driven by the table source', () => {
    const htmlA = renderLiveTableHtml('| A |\n| --- |');
    const htmlB = renderLiveTableHtml('| B |\n| --- |');
    const a1 = new LiveTableWidget('| A |\n| --- |', htmlA);
    const a2 = new LiveTableWidget('| A |\n| --- |', htmlA);
    const b1 = new LiveTableWidget('| B |\n| --- |', htmlB);

    expect(a1.eq(a2)).toBe(true);
    expect(a1.eq(b1)).toBe(false);
  });

  it('produces a read-only block element with the preview table structure', () => {
    const html = renderLiveTableHtml('| A | B |\n| --- | --- |\n| 1 | 2 |');
    const el = new LiveTableWidget('| A | B |\n| --- | --- |\n| 1 | 2 |', html).toDOM();
    expect(el.classList.contains('cm-live-table')).toBe(true);
    expect(el.getAttribute('contenteditable')).toBe('false');
    expect(el.querySelector('table')).not.toBeNull();
    expect(el.querySelectorAll('th').length).toBe(2);
    expect(el.querySelectorAll('td').length).toBe(2);
  });

  it('mounts the table widget in a real editor and reveals source inside the table', async () => {
    const parent = document.createElement('div');
    document.body.appendChild(parent);
    const doc = 'Intro\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\nAfter';
    const tableFrom = doc.indexOf('| A | B |');
    const view = new EditorView({
      state: EditorState.create({
        doc,
        selection: { anchor: 0 },
        extensions: [markdown({ base: markdownLanguage }), liveMarkdownExtensions()],
      }),
      parent,
    });

    // Let the language parser finish before asserting.
    await new Promise((r) => setTimeout(r, 100));

    expect(view.contentDOM.querySelector('.cm-live-table')).not.toBeNull();
    expect(view.contentDOM.textContent).not.toContain('| A | B |');

    // Put the cursor inside the table: the raw source must come back.
    view.dispatch({ selection: { anchor: tableFrom + 2 } });
    await new Promise((r) => setTimeout(r, 20));

    expect(view.contentDOM.querySelector('.cm-live-table')).toBeNull();
    expect(view.state.doc.sliceString(0, 9)).toContain('Intro');

    view.destroy();
    parent.remove();
  });
});
