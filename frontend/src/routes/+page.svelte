<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { open } from '@tauri-apps/plugin-dialog';
  import {
    EditorView,
    drawSelection,
    dropCursor,
    highlightSpecialChars,
    highlightActiveLine,
    lineNumbers,
    keymap,
  } from '@codemirror/view';
  import {
    history,
    defaultKeymap,
    historyKeymap,
    undo,
  } from '@codemirror/commands';
  import {
    bracketMatching,
    defaultHighlightStyle,
    syntaxHighlighting,
  } from '@codemirror/language';
  import { closeBrackets, autocompletion } from '@codemirror/autocomplete';
  import { search } from '@codemirror/search';
  import { Compartment } from '@codemirror/state';
  import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
  import { oneDark } from '@codemirror/theme-one-dark';
  import { marked } from 'marked';
  import DOMPurify from 'dompurify';
  // mermaid is ~500 KB — lazy-loaded on demand (first mermaid block render) to
  // keep the cold start under a second.
  let mermaid: typeof import('mermaid').default | null = null;
  async function getMermaid() {
    if (!mermaid) {
      mermaid = (await import('mermaid')).default;
    }
    return mermaid;
  }
  // Theme the diagrams were last initialized with; re-initialized when the app theme changes
  // (a dark-themed diagram on the light preview had near-invisible edges and labels).
  let mermaidInitialized: 'dark' | 'default' | null = null;
  const mermaidThemeNow = (): 'dark' | 'default' =>
    typeof document !== 'undefined' && !document.documentElement.classList.contains('dark') ? 'default' : 'dark';
  async function ensureMermaidInitialized() {
    const theme = mermaidThemeNow();
    if (mermaidInitialized === theme) return;
    const m = await getMermaid();
    m.initialize({
      startOnLoad: false,
      theme,
      securityLevel: 'strict',
      suppressErrorRendering: true,
    });
    mermaidInitialized = theme;
  }
  import { Button, Input, Badge } from '@cecepazhar/caui';

  import { confirmModal, showToast } from '$lib/stores/uiNotifications.svelte';
  import { createDocSaver } from '$lib/utils/docSaver';
  import { registerLeaveGuard } from '$lib/utils/leaveGuard';
  import { t, getLocale } from '$lib/i18n/index.svelte';
  import { page } from '$app/state';
  import {
    getDocTabs,
    getActiveTabId,
    getActiveTab,
    openTab,
    closeTab,
    closeOtherTabs,
    closeTabsToRight,
    closeAllTabs,
    moveTab,
    setActiveTab,
    setDirty,
    restoreTabs,
    getViewMode,
    setViewMode,
    registerExporterHandler,
    setIsSavingDoc,
    getIsOutlineOpen,
    setIsOutlineOpen,
    toggleOutline,
    setTabVersionStamp,
    getTabVersionStamp,
    setTabChangedOnDisk,
    getTabChangedOnDisk,
    type DocTab,
    type ViewMode,
  } from '$lib/stores/docTabs.svelte';
  import type { WorkspaceFileContent, WorkspaceChangesPayload } from '$lib/api/generated_bindings';
  import {
    updateDocumentContext,
    registerEditorApplyHandler,
    registerEditorUndoHandler,
    type EditorApplyMode,
  } from '$lib/stores/documentContext.svelte';
  import { liveMarkdownExtensions } from '$lib/utils/liveMarkdown';
  import { getRenderCoordinator } from '$lib/render/renderCoordinator';
  import { patchDomPreview } from '$lib/render/incrementalRender';
  import {
    installMarkdownExtensions,
    renderMarkdownToHtml,
    toggleNthTask,
    parseCodeFileRef,
  } from '$lib/utils/markdownRender';
  import { highlightToHtml } from '$lib/utils/highlight';
  import {
    isAllowedImage,
    MAX_IMAGE_BYTES,
    buildImageMarkdown,
    fileToBase64 as fileToBase64Util,
  } from '$lib/utils/imageInsert';
  import { extractSection, hashString } from '$lib/utils/markdownRender';
  import {
    buildIndex,
    getBacklinks,
    findUnlinkedMentions,
    renameLinksInContent,
    noteKey,
    parseNote,
    slugify,
    graphData,
    forceLayout,
    type NoteIndex,
    type Backlink,
  } from '$lib/utils/knowledge';
  import QuickSwitcher from '$lib/components/QuickSwitcher.svelte';
  import PdfViewer from '$lib/components/PdfViewer.svelte';
  import KnowledgePanel from '$lib/components/KnowledgePanel.svelte';
  import GraphView from '$lib/components/GraphView.svelte';
  import {
    markdownKeymap,
    editingKeymap,
    slashCompletionSource,
    wikilinkCompletionSource,
  } from '$lib/utils/editorCommands';

  import FileTreeNode from '$lib/components/FileTreeNode.svelte';
  import MarkdownFormatToolbar from '$lib/components/MarkdownFormatToolbar.svelte';
  import ContextualAiActionBar from '$lib/components/ContextualAiActionBar.svelte';
  import PresentationModal from '$lib/components/PresentationModal.svelte';
  import OutlineDrawer from '$lib/components/OutlineDrawer.svelte';
  import type { FileNode } from '$lib/types/fileTree';
  import {
    formatMarkdownTable,
    htmlTableToMarkdown,
    tsvToMarkdown,
  } from '$lib/utils/markdownTools';
  import {
    buildBlockMap,
    lineBlockToPreviewScroll,
    previewScrollToLine,
  } from '$lib/utils/scrollSync';
  import { getPro } from '$lib/stores/pro.svelte';
  import { getTheme } from '$lib/stores/theme.svelte';
  import { openAiChat } from '$lib/stores/aiChat.svelte';
  import {
    getSidebarPanelStore,
    setActiveSidebarPanel,
    setSidebarVisible,
    toggleSidebarVisible,
    type SidebarPanel
  } from '$lib/stores/sidebarPanel.svelte';
  import { getPerformance, renderDelayMs } from '$lib/stores/performance.svelte';
  const perfSettings = getPerformance();
  import { beforeNavigate, goto } from '$app/navigation';

  // State
  let workspacePath = $state<string>('.');
  let fileTree = $state<FileNode[]>([]);
  let expandedDirs = $state<Set<string>>(new Set());
  let folderNavHistory = $state<string[]>([]); // breadcrumb trail of visited folder paths
  // Sidebar column visibility lives in the shared store so the icon rail can reopen it.
  const showFileTree = $derived(getSidebarPanelStore().visible);
  // Flatten fileTree into a Set of all file paths (non-dir) for auto-linking inline code
  const knownFilesSet = $derived.by(() => {
    const set = new Set<string>();
    function walk(nodes: FileNode[]) {
      for (const n of nodes) {
        if (!n.is_dir) set.add(n.path);
        if (n.children) walk(n.children);
      }
    }
    walk(fileTree);
    return set;
  });

  let currentFilePath = $state<string | null>(null);
  let selectedFileNode = $state<FileNode | null>(null);
  let fileClipboard = $state<{ mode: 'copy' | 'cut'; node: FileNode } | null>(null);

  // File-tree sort control (applied to the top-level tree on each change)
  type TreeSortMode = 'name_asc' | 'name_desc' | 'date_desc' | 'date_asc' | 'size_desc' | 'size_asc';
  let treeSortMode = $state<TreeSortMode>((() => {
    try {
      return (localStorage.getItem('camark_tree_sort') as TreeSortMode) || 'name_asc';
    } catch {
      return 'name_asc';
    }
  })());
  let showSortMenu = $state<boolean>(false);
  const sortModeLabels: Record<TreeSortMode, string> = {
    name_asc: 'Nama A→Z (Natural)',
    name_desc: 'Nama Z→A (Natural)',
    date_desc: 'Terbaru (Modif)',
    date_asc: 'Terlama (Modif)',
    size_desc: 'Terbesar (Ukuran)',
    size_asc: 'Terkecil (Ukuran)',
  };
  function setTreeSortMode(m: TreeSortMode) {
    treeSortMode = m;
    showSortMenu = false;
    try {
      localStorage.setItem('camark_tree_sort', m);
    } catch { /* noop */ }
    applyTreeSort(fileTree);
  }
  function naturalCmp(a: string, b: string): number {
    // Numeric-aware comparison: split into digit / non-digit tokens so "2" < "10".
    function key(s: string): (number | string)[] {
      const parts: (number | string)[] = [];
      let m = /\d+|\D/g;
      let t: RegExpExecArray | null;
      while ((t = m.exec(s))) parts.push(/^\d+$/.test(t[0]) ? parseInt(t[0], 10) : t[0].toLowerCase());
      return parts;
    }
    const ka = key(a);
    const kb = key(b);
    const len = Math.max(ka.length, kb.length);
    for (let i = 0; i < len; i++) {
      const x = ka[i];
      const y = kb[i];
      if (x === undefined) return 1;
      if (y === undefined) return -1;
      if (typeof x === 'number' && typeof y === 'number') {
        if (x !== y) return x - y;
      } else if (typeof x === 'string' && typeof y === 'string') {
        if (x !== y) return x < y ? -1 : 1;
      } else {
        // number vs string: numbers sort before letters in natural order
        return typeof x === 'number' ? -1 : 1;
      }
    }
    return ka.length === kb.length ? 0 : ka.length - kb.length;
  }
  function sortNodeArray(nodes: FileNode[]): FileNode[] {
    const mode = treeSortMode;
    const sorted = [...nodes].sort((a, b) => {
      // Dirs always first
      if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
      switch (mode) {
        case 'name_asc':
          return naturalCmp(a.name, b.name);
        case 'name_desc':
          return naturalCmp(b.name, a.name);
        case 'date_desc':
          return (b.modified_at ?? 0) - (a.modified_at ?? 0);
        case 'date_asc':
          return (a.modified_at ?? 0) - (b.modified_at ?? 0);
        case 'size_desc':
          return (b.size_bytes ?? 0) - (a.size_bytes ?? 0);
        case 'size_asc':
          return (a.size_bytes ?? 0) - (b.size_bytes ?? 0);
        default:
          return naturalCmp(a.name, b.name);
      }
    });
    // Recurse into dirs' children
    for (const n of sorted) {
      if (n.is_dir && n.children && n.children.length > 0) {
        n.children = sortNodeArray(n.children);
      }
    }
    return sorted;
  }
  function applyTreeSort(nodes: FileNode[]) {
    fileTree = sortNodeArray(nodes);
  }

  interface FolderBookmark {
    id: string;
    name: string;
    path: string;
  }

  interface CustomWorkspace {
    id: string;
    name: string;
    folders: string[];
    favoritePaths: { path: string; name: string; is_dir: boolean }[];
    assetFolder?: string;
  }

  interface FolderFormationTemplate {
    id: string;
    title: string;
    description: string;
    folders: string[];
    isCustom?: boolean;
  }

  const baseFormations = $derived([
    {
      id: 'numeric_01_05',
      title: t('editor.templateTitle'),
      description: t('editor.templateDesc'),
      folders: [
        '01 - Planning & Requirement',
        '02 - Research & Architecture',
        '03 - Development & Sprints',
        '04 - QA & Testing',
        '05 - Release & Deployment'
      ]
    },
    {
      id: 'biz_startup',
      title: t('editor.templateBizTitle'),
      description: t('editor.templateBizDesc'),
      folders: [
        'Marketing',
        'Product',
        'Meeting & Minutes',
        'Finance & Legal',
        'Operations & Support'
      ]
    },
    {
      id: 'admin_kadin',
      title: t('editor.templateAdminTitle'),
      description: t('editor.templateAdminDesc'),
      folders: [
        'Administrasi Kadin Mukab',
        'CV Team',
        'Surat SP PKL',
        'Undangan',
        'Notulensi Rapat',
        'Laporan Kegiatan',
        'Arsip Dokumen'
      ]
    },
    {
      id: 'product_docs',
      title: t('editor.templateDocsTitle'),
      description: t('editor.templateDocsDesc'),
      folders: [
        '00 - Brief & Riset',
        '01 - Spesifikasi PRD',
        '02 - Arsitektur & Database',
        '03 - API & Integrasi',
        '04 - Rilis & Changelog'
      ]
    },
    {
      id: 'academic_writing',
      title: t('editor.templateAcademicTitle'),
      description: t('editor.templateAcademicDesc'),
      folders: [
        'Bab 1 - Pendahuluan',
        'Bab 2 - Tinjauan Pustaka',
        'Bab 3 - Metodologi',
        'Bab 4 - Hasil & Pembahasan',
        'Bab 5 - Kesimpulan',
        'Lampiran & Data'
      ]
    }
  ]);

  // Workspace Multi-Root State
  let customWorkspaces = $state<CustomWorkspace[]>([]);
  let activeWorkspace = $state<CustomWorkspace | null>(null);

  // I-02: configurable asset folder name (default `assets`). Read from the active
  // workspace, falling back to the default for single-root / no-workspace mode.
  const assetFolderName = $derived<string>(activeWorkspace?.assetFolder?.trim() || 'assets');
  let multiRootFolders = $state<string[]>([]);
  let multiRootTrees = $state<FileNode[]>([]);
  let customTemplates = $state<FolderFormationTemplate[]>([]);

  let showWorkspaceManagerModal = $state<boolean>(false);
  let showSaveWorkspaceModal = $state<boolean>(false);
  let workspaceModalName = $state<string>('');

  let showCreateTemplateModal = $state<boolean>(false);
  let newTemplateTitle = $state<string>('');
  let newTemplateDesc = $state<string>('');
  let newTemplateFoldersText = $state<string>('');

  let folderBookmarks = $state<FolderBookmark[]>([]);
  let showBookmarksDropdown = $state<boolean>(false);
  let showFormationModal = $state<boolean>(false);

  let fileContextMenu = $state<{
    open: boolean;
    x: number;
    y: number;
    node: FileNode | null;
    isBackground: boolean;
  }>({
    open: false,
    x: 0,
    y: 0,
    node: null,
    isBackground: false,
  });

  let fileModal = $state<{
    open: boolean;
    type: 'file' | 'folder';
    targetDir: string;
    name: string;
    error: string | null;
  }>({
    open: false,
    type: 'file',
    targetDir: '',
    name: '',
    error: null,
  });

  let renameModal = $state<{
    open: boolean;
    node: FileNode | null;
    name: string;
    error: string | null;
  }>({
    open: false,
    node: null,
    name: '',
    error: null,
  });

  let deleteModal = $state<{
    open: boolean;
    node: FileNode | null;
    loading: boolean;
  }>({
    open: false,
    node: null,
    loading: false,
  });
  let isVaultMode = $state<boolean>(false);
  let isVaultUnlocked = $state<boolean>(false);
  let vaultModalOpen = $state<boolean>(false);
  // Set when the user explicitly cancels the vault unlock/setup modal while still on
  // the Vault panel. Prevents the panel-sync $effect from immediately re-opening the
  // modal (which made the dialog feel "blocking" — cancel had no visible effect and the
  // menu behind it stayed inaccessible). Cleared only when the user actively switches
  // away from and back to the Vault panel.
  let vaultModalDismissed = $state<boolean>(false);

  // ---- Unified sidebar panel state (driven by the icon rail in +layout.svelte) ----
  const sidebarPanelStore = getSidebarPanelStore();
  const sidebarPanel = $derived<SidebarPanel>(sidebarPanelStore.activePanel);
  const panelIsFiles = $derived(sidebarPanel === 'files');
  const panelIsVault = $derived(sidebarPanel === 'vault');
  const panelIsSearch = $derived(sidebarPanel === 'search');
  const panelIsBookmarks = $derived(sidebarPanel === 'bookmarks');
  const panelIsKnowledge = $derived(sidebarPanel === 'knowledge');

  // Global search state
  let searchQuery = $state<string>('');
  let searchResults = $state<Array<{ path: string; line: number; snippet: string; title: string }>>([]);
  let isSearching = $state<boolean>(false);
  let searchDebounce: ReturnType<typeof setTimeout> | null = null;

  // Knowledge map state
  let knowledgeCenterDoc = $state<string | null>(null);

  // Sync vault mode with the active sidebar panel (icon rail drives it).
  $effect(() => {
    // Track panel transitions to clear the cancel-dismissed latch. Whenever the
    // user navigates to a non-Vault panel then back to Vault, they get a fresh
    // prompt; the latch only suppresses immediate re-opens within the same visit.
    const wasVault = panelIsVault;
    if (!wasVault) {
      vaultModalDismissed = false;
    }
    if (panelIsVault && !isVaultMode) {
      if (vaultModalDismissed) {
        // The user cancelled this session's prompt; do not force it back open.
        return;
      }
      enterVaultMode();
    } else if (panelIsFiles && isVaultMode) {
      leaveVaultMode();
    }
    if (panelIsKnowledge && !knowledgeCenterDoc && currentFilePath) {
      knowledgeCenterDoc = currentFilePath;
    }
  });
  let vaultPassword = $state<string>('');

  // Split Comparison Pane State
  let isCompareMode = $state<boolean>(false);
  let compareTabId = $state<string | null>(null);
  let compareContent = $state<string>('');
  let compareHtml = $state<string>('');
  let compareTitle = $state<string>('');

  let vaultConfirmPassword = $state<string>('');
  let isVaultSetup = $state<boolean>(false);
  let vaultPasswordError = $state<string>('');
  let isVaultModalLoading = $state<boolean>(false);
  let vaultDocs = $state<any[]>([]);
  let currentDocTitle = $state<string>('Untitled Document.md');
  const DEMO_MD_EN = `# Welcome to CAMark Pro

High-performance, privacy-focused, and distraction-free Markdown studio.

## Pro Highlights:
- [x] **GFM Markdown & Code Block Header** with Copy Button
- [x] **Integrated KaTeX Math Engine**: $\\int_{-\\infty}^\\infty e^{-x^2} dx = \\sqrt{\\pi}$
- [x] **Visual Mermaid Flowcharts**
- [x] **Dual Storage**: Local Filesystem & SQLCipher Vault (Argon2id Zero-Knowledge)

\`\`\`mermaid
graph TD;
    A[Open Document] --> B{Select Storage};
    B -->|Direct File| C[Workspace Filesystem];
    B -->|Encrypted| D[SQLCipher Vault];
    C --> E[Live Preview & KaTeX];
    D --> E;
\`\`\`

| Component | Status | Architecture Notes |
| :--- | :--- | :--- |
| UI Shell | Elevated Card | Matching CATerm Pro |
| Encryption | Zero-Knowledge | SQLCipher + Argon2id Hash |
| Typography | Pro Markdown | Clean headings, zebra tables, code pills |
| Rendering | Hybrid Engine | Marked + KaTeX + Mermaid |

> "Privacy and speed are not trade-offs; they are the foundation of modern productivity tools."
`;

  const DEMO_MD_ID = `# Selamat Datang di CAMark Pro

Studio Markdown berkinerja tinggi, berorientasi keamanan, dan tanpa distraksi.

## Fitur Unggulan Pro:
- [x] **GFM Markdown & Code Block Header** dengan Copy Button
- [x] **KaTeX Math Engine Terintegrasi**: $\\int_{-\\infty}^\\infty e^{-x^2} dx = \\sqrt{\\pi}$
- [x] **Diagram Alur Mermaid Visual**
- [x] **Penyimpanan Ganda**: Filesystem Lokal & Brankas SQLCipher (Argon2id Zero-Knowledge)

\`\`\`mermaid
graph TD;
    A[Buka Dokumen] --> B{Pilih Media};
    B -->|Berkas Langsung| C[Filesystem Workspace];
    B -->|Enkripsi| D[Vault SQLCipher];
    C --> E[Live Preview & KaTeX];
    D --> E;
\`\`\`

| Komponen | Status Standar | Keterangan Arsitektur |
| :--- | :--- | :--- |
| UI Shell | Elevated Card | Identik dengan CATerm Pro |
| Enkripsi | Zero-Knowledge | SQLCipher + Argon2id Hash |
| Tipografi | Pro Markdown | Heading bersih, zebra table, code pill |
| Rendering | Hybrid Engine | Marked + KaTeX + Mermaid |

> "Privasi dan kecepatan bukanlah kompromi, melainkan fondasi setiap perkakas produktivitas modern."
`;

  const initialActiveTab = getActiveTab();
  let rawMarkdown = $state<string>(initialActiveTab ? '' : (getLocale() === 'id' ? DEMO_MD_ID : DEMO_MD_EN));
  let renderedHtml = $state<string>('');
  let renderedSvgHtml = $state<string>('');
  let binaryPreviewData = $state<string>('');
  let binaryPreviewMime = $state<string>('');

  // Multi-document tabs reactive state
  const tabs = $derived(getDocTabs());
  const activeTabId = $derived(getActiveTabId());
  const activeTab = $derived(getActiveTab());
  const pro = getPro();

  // I-02: absolute directory containing the active document. Image links in the
  // markdown are relative to this dir (assets live in <doc_dir>/<assetFolder>),
  // so the preview resolves `assets/foo.png` against this absolute base.
  const activeDocBaseDir = $derived.by<string | null>(() => {
    if (!currentFilePath || currentFilePath.startsWith('vault://')) return null;
    // currentFilePath is workspace-relative (e.g. `notes/sub/file.md`); join with
    // the workspace root. If it's already absolute, use its dir directly.
    if (currentFilePath.startsWith('/')) {
      return currentFilePath.replace(/\/[^/]+$/, '') || '/';
    }
    const relDir = currentFilePath.includes('/') ? currentFilePath.slice(0, currentFilePath.lastIndexOf('/')) : '';
    const root = (workspacePath === '.' ? '' : workspacePath.replace(/\/+$/, ''));
    const base = relDir ? `${root}/${relDir}` : root;
    return base === '' ? null : base;
  });

  // Opsi A: hide the tab scroll buttons when there are few open tabs — with a
  // short strip there is nothing to scroll, so the left/right chevron buttons
  // just waste horizontal space. Threshold: 8 tabs.
  const tabsFew = $derived(tabs.length < 8);

  // View mode: 'editor' | 'live' | 'split' | 'preview' (synchronized via docTabs store)
  const viewMode = $derived(getViewMode());
  let isSaving = $state<boolean>(false);
  let isLoadingTabDoc = false;
  $effect(() => {
    setIsSavingDoc(isSaving);
  });

  // Tabs scroll & overflow container reference
  let tabsContainerEl = $state<HTMLDivElement | null>(null);

  // Tab drag-and-drop reorder. A private MIME type keeps the file tree and the editor from
  // reacting to a tab being dragged.
  const TAB_DND_TYPE = 'application/x-camark-tab';
  let draggingTabId = $state<string | null>(null);
  let tabDropTarget = $state<{ id: string; after: boolean } | null>(null);

  function handleTabDragStart(e: DragEvent, id: string) {
    if (!e.dataTransfer) return;
    draggingTabId = id;
    e.dataTransfer.setData(TAB_DND_TYPE, id);
    e.dataTransfer.effectAllowed = 'move';
  }

  function handleTabDragOver(e: DragEvent, id: string) {
    if (!draggingTabId || !e.dataTransfer?.types.includes(TAB_DND_TYPE)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const after = e.clientX > rect.left + rect.width / 2;
    if (tabDropTarget?.id !== id || tabDropTarget.after !== after) {
      tabDropTarget = { id, after };
    }
  }

  function handleTabDrop(e: DragEvent, id: string) {
    if (!draggingTabId) return;
    e.preventDefault();
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    moveTab(draggingTabId, id, e.clientX > rect.left + rect.width / 2);
    handleTabDragEnd();
  }

  function handleTabDragEnd() {
    draggingTabId = null;
    tabDropTarget = null;
  }

  function scrollTabsLeft() {
    if (tabsContainerEl) {
      tabsContainerEl.scrollBy({ left: -160, behavior: 'smooth' });
    }
  }

  function scrollTabsRight() {
    if (tabsContainerEl) {
      tabsContainerEl.scrollBy({ left: 160, behavior: 'smooth' });
    }
  }

  function handleTabsWheel(e: WheelEvent) {
    if (tabsContainerEl && e.deltaY) {
      e.preventDefault();
      tabsContainerEl.scrollLeft += e.deltaY;
    }
  }

  $effect(() => {
    if (activeTabId && tabsContainerEl) {
      const activeEl = tabsContainerEl.querySelector(`[data-tab-id="${CSS.escape(activeTabId)}"]`);
      if (activeEl) {
        activeEl.scrollIntoView({ behavior: 'smooth', block: 'nearest', inline: 'nearest' });
      }
    }
  });

  // Zen & Focus Mode
  let isZenMode = $state<boolean>(false);
  // Split preview visible when compare mode is on and we're not in editor-only modes
  const showSplitPreview = $derived(isCompareMode && viewMode !== 'editor' && viewMode !== 'live' && !isZenMode);
  let isPresentationOpen = $state<boolean>(false);
  const isOutlineOpen = $derived(getIsOutlineOpen());

  // Text selection & AI Copilot Action Bar
  let selectedText = $state<string>('');
  let selectionRange = $state<{ from: number; to: number } | null>(null);

  // Synchronized scroll state (60fps requestAnimationFrame)
  let isSyncingEditor = false;
  let isSyncingPreview = false;
  let syncRafId: number | null = null;

  // Stats calculation
  let wordCount = $derived(rawMarkdown.trim() ? rawMarkdown.trim().split(/\s+/).length : 0);
  let charCount = $derived(rawMarkdown.length);
  let lineCount = $derived(rawMarkdown.split('\n').length);
  let readingTimeMin = $derived(Math.max(1, Math.ceil(wordCount / 200)));

  let editorElement = $state<HTMLDivElement | null>(null);
  let previewElement = $state<HTMLElement | null>(null);
  let previewContainer = $state<HTMLElement | null>(null);

  // Preview lifecycle: `previewContainer` is bound by a conditional branch
  // (preview / split / compare), and Svelte discards the first-paint `{@html}`
  // as soon as the binding resolves. renderMarkdown() runs on load and on
  // typing, but not on a mode switch — without this effect the pane stays
  // blank after switching from Live/Editor. rawMarkdown is untracked so only
  // container/mode changes trigger a render (typing goes through scheduleRender).
  $effect(() => {
    const container = previewContainer;
    const mode = viewMode;
    if (!container || (mode !== 'preview' && mode !== 'split')) return;
    untrack(() => {
      if (!rawMarkdown) {
        container.replaceChildren();
        return;
      }
      void renderMarkdown(rawMarkdown);
    });
  });

  let editorView = $state<EditorView | null>(null);

  const languageCompartment = new Compartment();
  const lineWrappingCompartment = new Compartment();
  const liveMarkdownCompartment = new Compartment();
  const lineNumbersCompartment = new Compartment();
  // oneDark was applied unconditionally, so in light mode the editor drew #abb2bf text on a
  // white page. The theme now follows the app theme.
  const editorThemeCompartment = new Compartment();
  const lightEditorTheme = EditorView.theme(
    {
      '&': { color: '#27272a', backgroundColor: 'transparent' },
      '.cm-content': { caretColor: '#0891b2' },
      '.cm-cursor, .cm-dropCursor': { borderLeftColor: '#0891b2' },
      '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
        backgroundColor: '#a5f3fc80'
      },
      '.cm-activeLine': { backgroundColor: '#0891b20d' },
      '.cm-gutters': { backgroundColor: 'transparent', color: '#a1a1aa', border: 'none' }
    },
    { dark: false }
  );
  const editorThemeFor = (name: string) => (name === 'light' ? lightEditorTheme : oneDark);
  const appTheme = getTheme();
  let lastAppTheme = appTheme.name;
  $effect(() => {
    const name = appTheme.name;
    const ext = editorThemeFor(name);
    untrack(() => {
      editorView?.dispatch({ effects: editorThemeCompartment.reconfigure(ext) });
      if (name !== lastAppTheme) {
        lastAppTheme = name;
        void rethemeMermaidDiagrams();
      }
    });
  });

  /** Re-renders diagrams already in the preview with the current theme (after a theme toggle). */
  async function rethemeMermaidDiagrams() {
    const containers = document.querySelectorAll<HTMLElement>('[data-mermaid-src]');
    if (containers.length === 0) return;
    await ensureMermaidInitialized();
    const m = await getMermaid();
    for (const container of containers) {
      const code = container.dataset.mermaidSrc ?? '';
      const cacheKey = hashString(mermaidThemeNow() + code);
      try {
        let safeSvg = mermaidSvgCache.get(cacheKey);
        if (!safeSvg) {
          const { svg } = await m.render(`mermaid-svg-${cacheKey}`, code);
          safeSvg = DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true, svgFilters: true }, ADD_TAGS: ['foreignObject'], HTML_INTEGRATION_POINTS: { foreignobject: true } });
          if (mermaidSvgCache.size > 100) mermaidSvgCache.clear();
          mermaidSvgCache.set(cacheKey, safeSvg);
        }
        container.innerHTML = safeSvg;
        container.dataset.mermaidHash = cacheKey;
      } catch {
        // Keep the diagram as it was; the next edit re-renders it anyway.
      }
    }
  }

  $effect(() => {
    if (editorView) {
      const shouldWrap = isZenMode || viewMode === 'live' || isMarkdownFile(currentFilePath);
      editorView.dispatch({
        effects: lineWrappingCompartment.reconfigure(shouldWrap ? EditorView.lineWrapping : []),
      });
    }
  });

  $effect(() => {
    if (editorView) {
      editorView.dispatch({
        effects: liveMarkdownCompartment.reconfigure(viewMode === 'live' ? liveMarkdownExtensions() : []),
      });
    }
  });

  $effect(() => {
    if (editorView) {
      const showNums = !isMarkdownFile(currentFilePath) && viewMode === 'editor';
      editorView.dispatch({
        effects: lineNumbersCompartment.reconfigure(showNums ? lineNumbers() : []),
      });
    }
  });

  // Lazy language modules: import on demand to keep the initial bundle small.
  // The markdown editor is the default (used for the majority of files), so it
  // is the only one loaded synchronously. Code languages load on first use.
  async function getLanguageExtension(filename: string) {
    const lower = (filename || '').toLowerCase();
    if (lower.endsWith('.rs')) {
      const m = await import('@codemirror/lang-rust');
      return m.rust();
    }
    if (lower.endsWith('.py') || lower.endsWith('.pyw')) {
      const m = await import('@codemirror/lang-python');
      return m.python();
    }
    if (
      lower.endsWith('.js') ||
      lower.endsWith('.mjs') ||
      lower.endsWith('.cjs') ||
      lower.endsWith('.ts') ||
      lower.endsWith('.mts') ||
      lower.endsWith('.cts') ||
      lower.endsWith('.jsx') ||
      lower.endsWith('.tsx')
    ) {
      const m = await import('@codemirror/lang-javascript');
      const typescript = lower.endsWith('.ts') || lower.endsWith('.tsx') || lower.endsWith('.mts') || lower.endsWith('.cts');
      const jsx = lower.endsWith('.jsx') || lower.endsWith('.tsx') || lower.endsWith('.js');
      return m.javascript({ typescript, jsx });
    }
    if (lower.endsWith('.json') || lower.endsWith('.jsonc') || lower.endsWith('.json5')) {
      const m = await import('@codemirror/lang-json');
      return m.json();
    }
    if (
      lower.endsWith('.html') ||
      lower.endsWith('.htm') ||
      lower.endsWith('.svg') ||
      lower.endsWith('.svelte') ||
      lower.endsWith('.vue')
    ) {
      const m = await import('@codemirror/lang-html');
      return m.html();
    }
    if (lower.endsWith('.css') || lower.endsWith('.scss') || lower.endsWith('.sass') || lower.endsWith('.less')) {
      const m = await import('@codemirror/lang-css');
      return m.css();
    }
    return markdown({ base: markdownLanguage });
  }

  function isMarkdownFile(pathOrTitle: string | null): boolean {
    if (!pathOrTitle) return true;
    if (pathOrTitle.startsWith('vault://')) return true;
    const lower = pathOrTitle.toLowerCase();
    return (
      lower.endsWith('.md') ||
      lower.endsWith('.markdown') ||
      lower.endsWith('.mdown') ||
      lower.endsWith('.mkd') ||
      lower.endsWith('.txt') ||
      lower.endsWith('.text')
    );
  }

  function isSvgFile(pathOrTitle: string | null): boolean {
    if (!pathOrTitle) return false;
    const lower = pathOrTitle.toLowerCase();
    return lower.endsWith('.svg') || lower.endsWith('svg://');
  }

  function isPdfFile(pathOrTitle: string | null): boolean {
    if (!pathOrTitle) return false;
    const lower = pathOrTitle.toLowerCase();
    return lower.endsWith('.pdf');
  }

  function isOfficeFile(pathOrTitle: string | null): boolean {
    if (!pathOrTitle) return false;
    const lower = pathOrTitle.toLowerCase();
    return lower.endsWith('.docx') || lower.endsWith('.doc') || lower.endsWith('.xlsx') || lower.endsWith('.pptx');
  }

  function isHtmlFile(pathOrTitle: string | null): boolean {
    if (!pathOrTitle) return false;
    const lower = pathOrTitle.toLowerCase();
    return lower.endsWith('.html') || lower.endsWith('.htm');
  }

  function escapeHtml(str: string): string {
    return str
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#039;');
  }

  // Custom marked renderer for Pro Markdown (Zebra tables, code block headers with copy buttons)
  const proRenderer = new marked.Renderer();

  // Custom heading renderer: inject id slugs so internal anchor links (e.g. #3-core-architecture)
  // resolve within the scrollable preview container.
  const originalHeading = proRenderer.heading;
  proRenderer.heading = function (token: any) {
    const text = typeof token === 'object' ? token.text : arguments[0];
    const depth = typeof token === 'object' ? token.depth : arguments[1];
    const plain = String(text).replace(/<[^>]+>/g, '');
    const slug = plain
      .toLowerCase()
      .replace(/\/\s*$/, '')
      .replace(/[^\w\s-]/g, '')
      .trim()
      .replace(/\s+/g, '-');
    const html = originalHeading.call(this, token);
    return html.replace(/^<h(\d)[^>]*>/, `<h$1 id="${slug}">`);
  };

  // Custom Table with modern wrapper
  const originalTable = proRenderer.table;
  proRenderer.table = function (token: any) {
    const tableHtml = originalTable.call(this, token);
    return `<div class="markdown-table-wrapper">${tableHtml}</div>`;
  };

  // Custom Code block with header bar + language pill + copy button
  proRenderer.code = function (token: any) {
    const code = typeof token === 'object' ? token.text : arguments[0];
    const lang = (typeof token === 'object' ? token.lang : arguments[1]) || 'text';

    if (lang === 'mermaid') {
      return `<pre class="mermaid-block"><code class="language-mermaid">${escapeHtml(code)}</code></pre>`;
    }

    const encodedCode = encodeURIComponent(code);
    return `<div class="code-block-wrapper" data-lang="${escapeHtml(String(lang))}">
      <div class="code-block-header">
        <span class="code-lang-pill">${escapeHtml(String(lang))}</span>
        <button type="button" class="code-copy-btn" data-code="${encodedCode}">
          <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z"/></svg>
          ${t('common.copy')}
        </button>
      </div>
      <pre><code class="language-${escapeHtml(String(lang))}">${escapeHtml(code)}</code></pre>
    </div>`;
  };

  marked.use({ renderer: proRenderer });
  installMarkdownExtensions();

  function toggleFileTree() {
    toggleSidebarVisible();
  }

  async function toggleDir(path: string) {
    const next = new Set(expandedDirs);
    if (next.has(path)) {
      next.delete(path);
      expandedDirs = next;
    } else {
      next.add(path);
      expandedDirs = next;

      // Lazy load children if not loaded or empty
      const node = findNodeByPath(fileTree, path);
      if (node && (!node.children || node.children.length === 0)) {
        try {
          const freshChildren = await invoke<FileNode[]>("workspace_list_directory", { dirPath: path });
          node.children = sortNodeArray(freshChildren);
          fileTree = [...fileTree]; // trigger reactivity
        } catch (e) {
          console.warn('Failed to lazy load dir:', path, e);
        }
      }
    }
  }

  // Synchronized Scrolling Logic (P-04 Line-Based)
  function syncScrollEditorToPreview() {
    if (isSyncingPreview || !editorView || !previewElement || viewMode !== 'split') return;
    if (syncRafId) cancelAnimationFrame(syncRafId);
    syncRafId = requestAnimationFrame(() => {
      isSyncingEditor = true;
      const scrollDom = editorView!.scrollDOM;
      const editorMax = scrollDom.scrollHeight - scrollDom.clientHeight;
      if (editorMax > 0 && previewElement) {
        const blockMap = buildBlockMap(previewContainer || previewElement, previewElement);
        if (blockMap.length > 0) {
          const blockInfo = editorView!.lineBlockAtHeight(scrollDom.scrollTop);
          const topVisibleLine = editorView!.state.doc.lineAt(blockInfo.from).number;
          const targetScroll = lineBlockToPreviewScroll(
            topVisibleLine,
            blockMap,
            previewElement.scrollHeight,
            previewElement.clientHeight
          );
          previewElement.scrollTop = targetScroll;
        } else {
          const ratio = scrollDom.scrollTop / editorMax;
          const previewMax = previewElement.scrollHeight - previewElement.clientHeight;
          previewElement.scrollTop = ratio * previewMax;
        }
      }
      setTimeout(() => {
        isSyncingEditor = false;
      }, 40);
    });
  }

  function syncScrollPreviewToEditor() {
    if (isSyncingEditor || !editorView || !previewElement || viewMode !== 'split') return;
    if (syncRafId) cancelAnimationFrame(syncRafId);
    syncRafId = requestAnimationFrame(() => {
      isSyncingPreview = true;
      const previewMax = previewElement!.scrollHeight - previewElement!.clientHeight;
      if (previewMax > 0 && editorView) {
        const blockMap = buildBlockMap(previewContainer || previewElement, previewElement);
        if (blockMap.length > 0) {
          const totalLines = editorView!.state.doc.lines;
          const targetLine = previewScrollToLine(previewElement!.scrollTop, blockMap, totalLines);
          const lineInfo = editorView!.state.doc.line(Math.min(totalLines, Math.max(1, targetLine)));
          const block = editorView!.lineBlockAt(lineInfo.from);
          editorView!.scrollDOM.scrollTop = block.top;
        } else {
          const ratio = previewElement!.scrollTop / previewMax;
          const scrollDom = editorView!.scrollDOM;
          const editorMax = scrollDom.scrollHeight - scrollDom.clientHeight;
          scrollDom.scrollTop = ratio * editorMax;
        }
      }
      setTimeout(() => {
        isSyncingPreview = false;
      }, 40);
    });
  }

  // Smart Paste Handler (converts HTML tables and Excel TSV to Markdown table)
  function handleEditorPaste(e: ClipboardEvent): boolean {
    // I-01: image paste takes priority — clipboard image files are routed to the
    // workspace assets folder, not inserted as text.
    const imageFiles = e.clipboardData?.files ? Array.from(e.clipboardData.files).filter((f) => f.type.startsWith('image/')) : [];
    if (imageFiles.length > 0) {
      e.preventDefault();
      void handleImageFiles(imageFiles, 'paste');
      return true;
    }

    const html = e.clipboardData?.getData('text/html');
    const text = e.clipboardData?.getData('text/plain');

    if (html && html.includes('<table')) {
      const parser = new DOMParser();
      const doc = parser.parseFromString(html, 'text/html');
      const table = doc.querySelector('table');
      if (table) {
        e.preventDefault();
        const mdTable = htmlTableToMarkdown(table);
        insertTextIntoEditor(mdTable);
        showToast(t('editor.htmlTableConverted'), 'success');
        return true;
      }
    } else if (text && text.includes('\t') && text.includes('\n')) {
      // Spreadsheet TSV
      e.preventDefault();
      const mdTable = tsvToMarkdown(text);
      insertTextIntoEditor(mdTable);
      showToast(t('editor.spreadsheetConverted'), 'success');
      return true;
    }
    return false;
  }

  function insertTextIntoEditor(textToInsert: string) {
    if (!editorView) return;
    const sel = editorView.state.selection.main;
    editorView.dispatch({
      changes: { from: sel.from, to: sel.to, insert: textToInsert },
      selection: { anchor: sel.from + textToInsert.length },
    });
    editorView.focus();
  }

  // I-01: paste / drag-and-drop image handling. Saves each image to the active
  // document's assets folder and inserts a relative markdown image link.
  // `source` is 'paste' or 'drop' and only affects the toast copy.
  async function handleImageFiles(files: File[], source: 'paste' | 'drop') {
    // 1. Encrypted vault notes do not support external assets this phase.
    if (currentFilePath?.startsWith('vault://')) {
      showToast(t('editor.imageVaultUnsupported'), 'info');
      return;
    }
    // 2. Need a concrete workspace document to anchor the assets folder to.
    if (!currentFilePath) {
      showToast(t('editor.imageSaveFailed'), 'error');
      return;
    }

    for (const file of files) {
      // 3+4. Client-side type + size gate (backend re-validates; this just
      //      gives a fast, specific toast instead of a round-trip error).
      if (!isAllowedImage(file.type, file.size)) {
        showToast(
          file.size > MAX_IMAGE_BYTES ? t('editor.imageRejectedSize') : t('editor.imageRejectedType'),
          'error',
        );
        continue;
      }
      try {
        const b64 = await fileToBase64Util(file);
        const res = await invoke<{ link: string; stored_path: string; bytes: number }>(
          'workspace_save_image',
          { docPath: currentFilePath, dataB64: b64, mime: file.type, assetFolder: assetFolderName },
        );
        const link = res?.link ?? '';
        if (!link) throw new Error('no link returned');
        insertImageMarkdownAtCursor(link, file.name);
        showToast(t('editor.imageInserted'), 'success');
      } catch (err) {
        const msg: string =
          typeof err === 'string' ? err : ((err as { message?: string })?.message ?? String(err ?? ''));
        showToast(
          msg.includes('Unsupported')
            ? t('editor.imageRejectedType')
            : msg.includes('too large')
              ? t('editor.imageRejectedSize')
              : t('editor.imageSaveFailed'),
          'error',
        );
      }
    }
    // `source` is retained for potential future copy differentiation.
    void source;
  }

  function insertImageMarkdownAtCursor(link: string, fileName: string) {
    if (!editorView) return;
    const sel = editorView.state.selection.main;
    const doc = editorView.state.doc.toString();
    const before = sel.from > 0 ? doc.slice(sel.from - 1, sel.from) : '\n';
    const after = doc.slice(sel.to, sel.to + 1);
    const insert = buildImageMarkdown(link, fileName, before, after);
    editorView.dispatch({
      changes: { from: sel.from, to: sel.to, insert },
      selection: { anchor: sel.from + insert.length },
    });
    editorView.focus();
  }

  // Native drag-and-drop on the editor container. `dragover` must be prevented
  // to allow the drop; we only accept image drops (others fall through to the
  // default CM6 drop-cursor behaviour for text).
  function handleEditorDrop(e: DragEvent) {
    const files = e.dataTransfer?.files ? Array.from(e.dataTransfer.files) : [];
    if (files.length === 0) return;
    const hasImage = files.some((f) => f.type.startsWith('image/'));
    if (!hasImage) return; // let CM6 handle text/file drops otherwise
    e.preventDefault();
    e.stopPropagation();
    void handleImageFiles(files, 'drop');
  }
  function handleEditorDragOver(e: DragEvent) {
    const files = e.dataTransfer?.files ? Array.from(e.dataTransfer.files) : [];
    if (files.some((f) => f.type.startsWith('image/'))) {
      e.preventDefault();
    }
  }

  // Table Auto-Formatter
  function handleFormatDocumentTable() {
    if (!editorView) return;
    const sel = editorView.state.selection.main;
    if (sel.from !== sel.to) {
      const selected = editorView.state.sliceDoc(sel.from, sel.to);
      const formatted = formatMarkdownTable(selected);
      editorView.dispatch({
        changes: { from: sel.from, to: sel.to, insert: formatted },
      });
      showToast(t('editor.selectedTableFormatted'), 'success');
    } else {
      const docText = editorView.state.doc.toString();
      const tableBlockRegex = /((?:^[ \t]*\|.+$\n?){2,})/gm;
      let count = 0;
      const formattedDoc = docText.replace(tableBlockRegex, (match) => {
        count++;
        return formatMarkdownTable(match);
      });
      if (count > 0) {
        editorView.dispatch({
          changes: { from: 0, to: docText.length, insert: formattedDoc },
        });
        showToast(t('editor.alignTablesSuccess', { count }), 'success');
      } else {
        showToast(t('editor.noTablesFound'), 'info');
      }
    }
  }

  async function handleToggleZen() {
    if (!isZenMode && !(await invoke('verify_pro_feature', { feature: 'zen_mode' }).then(() => true).catch(() => false))) {
      showToast(t('pro.zenExclusive'), 'info');
      return;
    }
    isZenMode = !isZenMode;
    if (isZenMode) {
      setViewMode('editor');
      setSidebarVisible(false, false);
      showToast(t('editor.zenModeActive'), 'info');
    } else {
      setSidebarVisible(true, false);
      setViewMode('preview');
    }
  }

  function handleApplyAiResult(resultText: string) {
    if (!editorView || !selectionRange) return;
    editorView.dispatch({
      changes: { from: selectionRange.from, to: selectionRange.to, insert: resultText },
      selection: { anchor: selectionRange.from + resultText.length },
    });
    selectedText = '';
    selectionRange = null;
    editorView.focus();
  }

  function handleJumpToHeading(heading: { line: number; anchor: string }) {
    if (editorView) {
      const targetLine = Math.min(Math.max(1, heading.line), editorView.state.doc.lines);
      const linePos = editorView.state.doc.line(targetLine).from;
      editorView.dispatch({
        selection: { anchor: linePos },
        effects: EditorView.scrollIntoView(linePos, { y: 'start' }),
      });
      editorView.focus();
    }
    if (previewElement) {
      let target: Element | null = null;
      if (heading.anchor) {
        try {
          target = previewElement.querySelector('#' + CSS.escape(heading.anchor));
        } catch {
          target = null;
        }
      }
      if (!target) {
        const allHeadings = Array.from(previewElement.querySelectorAll('h1, h2, h3, h4, h5, h6'));
        target = allHeadings.find((el) => {
          const text = (el.textContent || '').trim().toLowerCase();
          return text.includes(heading.anchor.replace(/-/g, ' '));
        }) || null;
      }
      if (target) {
        target.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }
    }
  }

  onMount(() => {
    // Opsi A: clicking the folder icon in the rail resets the file explorer to
    // the workspace root (dispatched by +layout.svelte `handleNavClick`).
    const onResetFolderRoot = () => {
      if (workspacePath) {
        loadDirectory(workspacePath, true).catch((e) => console.warn('reset folder root:', e));
      }
    };
    window.addEventListener('camark:reset-folder-root', onResetFolderRoot);

    const unregisterApply = registerEditorApplyHandler((text: string, mode: EditorApplyMode) => {
      if (!editorView) return;
      const doc = editorView.state.doc;
      if (mode === 'append') {
        const insertPos = doc.length;
        const separator = doc.length > 0 && !doc.toString().endsWith('\n') ? '\n\n' : '';
        editorView.dispatch({
          changes: { from: insertPos, insert: separator + text },
          selection: { anchor: insertPos + separator.length + text.length },
          scrollIntoView: true,
        });
      } else if (mode === 'insert') {
        const sel = editorView.state.selection.main;
        editorView.dispatch({
          changes: { from: sel.from, to: sel.to, insert: text },
          selection: { anchor: sel.from + text.length },
          scrollIntoView: true,
        });
      } else {
        // replace
        editorView.dispatch({
          changes: { from: 0, to: doc.length, insert: text },
          selection: { anchor: text.length },
          scrollIntoView: true,
        });
      }
      editorView.focus();
    });

    const unregisterUndo = registerEditorUndoHandler(() => {
      if (editorView) {
        const undone = undo(editorView);
        editorView.focus();
        return undone;
      }
      return false;
    });

    const unregisterExporter = registerExporterHandler((type) => {
      if (type === 'pdf') {
        exportPdf();
      } else if (type === 'html') {
        exportHtml();
      }
    });

    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && (e.key === 'o' || e.key === 'O')) {
        e.preventDefault();
        showSwitcher = true;
      }
      if ((e.ctrlKey || e.metaKey) && e.altKey && (e.key === 'g' || e.key === 'G' || e.code === 'KeyG')) {
        e.preventDefault();
        showGraph = !showGraph;
      }
      if ((e.ctrlKey || e.metaKey) && e.altKey && (e.key === 'l' || e.key === 'L' || e.code === 'KeyL')) {
        e.preventDefault();
        showKnowledge = !showKnowledge;
      }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.code === 'KeyC' && !isInputLikeTarget(e.target)) {
        e.preventDefault();
        copyAsRichText();
      }
      if (e.key === 'Escape' && lightboxSrc) lightboxSrc = null;
      // Ctrl+B is now bold inside the editor; the file panel moved to Ctrl+\\.
      if ((e.ctrlKey || e.metaKey) && e.key === '\\') {
        e.preventDefault();
        toggleFileTree();
      }
      if ((e.ctrlKey || e.metaKey) && (e.key === 'p' || e.key === 'P')) {
        e.preventDefault();
        exportPdf();
      }
      if ((e.ctrlKey || e.metaKey) && (e.key === 'w' || e.key === 'W')) {
        e.preventDefault();
        if (activeTabId) {
          handleCloseTab(activeTabId);
        }
      }

      const isSidebarTarget = Boolean((e.target as HTMLElement)?.closest('.file-tree-sidebar'));
      const isInputTarget = Boolean((e.target as HTMLElement)?.closest('input, textarea, [contenteditable="true"]'));

      if (e.key === 'F2') {
        if (!isInputTarget && selectedFileNode) {
          e.preventDefault();
          triggerRename(selectedFileNode);
        }
      }

      if ((e.ctrlKey || e.metaKey) && (e.key === 'd' || e.key === 'D')) {
        if (!isInputTarget && selectedFileNode) {
          e.preventDefault();
          handleDuplicate(selectedFileNode);
        }
      }

      if (isSidebarTarget && !isInputTarget) {
        if (e.key === 'Delete') {
          if (selectedFileNode) {
            e.preventDefault();
            triggerDelete(selectedFileNode);
          }
        }
        if ((e.ctrlKey || e.metaKey) && (e.key === 'c' || e.key === 'C')) {
          if (selectedFileNode) {
            e.preventDefault();
            handleCopy(selectedFileNode);
          }
        }
        if ((e.ctrlKey || e.metaKey) && (e.key === 'x' || e.key === 'X')) {
          if (selectedFileNode) {
            e.preventDefault();
            handleCut(selectedFileNode);
          }
        }
        if ((e.ctrlKey || e.metaKey) && (e.key === 'v' || e.key === 'V')) {
          if (fileClipboard) {
            e.preventDefault();
            handlePaste(selectedFileNode?.is_dir ? selectedFileNode.path : workspacePath);
          }
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);

    // Restore saved tabs from local session storage (run first, before editor init)
    restoreTabs();
    const restored = getActiveTab();

    // Initialize CodeMirror 6 with oneDark theme and update listeners
    if (editorElement) {
      const view = new EditorView({
        doc: rawMarkdown,
        extensions: [
          highlightSpecialChars(),
          history(),
          drawSelection(),
          dropCursor(),
          syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
          bracketMatching(),
          closeBrackets(),
          EditorView.domEventHandlers({
            paste(event) {
              return handleEditorPaste(event);
            },
          }),
          search({ top: true }),
          autocompletion({
            override: [slashCompletionSource, wikilinkCompletionSource(noteNames, noteHeadings)],
            activateOnTyping: true,
          }),
          keymap.of([
            ...markdownKeymap,
            ...editingKeymap,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          highlightActiveLine(),
          lineNumbersCompartment.of(!isMarkdownFile(currentFilePath) && viewMode === 'editor' ? lineNumbers() : []),
          languageCompartment.of(markdown({ base: markdownLanguage })),
          editorThemeCompartment.of(editorThemeFor(appTheme.name)),
          lineWrappingCompartment.of(isZenMode || viewMode === 'live' || isMarkdownFile(currentFilePath) ? EditorView.lineWrapping : []),
          liveMarkdownCompartment.of(viewMode === 'live' ? liveMarkdownExtensions() : []),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) {
              rawMarkdown = update.state.doc.toString();
              scheduleRender();
              if (!isLoadingTabDoc) {
                const tabId = editorTabId();
                if (tabId) setDirty(tabId, true);
                docSaver.schedule();
              }
              updateDocumentContext({ active_doc_content: rawMarkdown });
            }
            if (update.selectionSet) {
              const sel = update.state.selection.main;
              if (sel.from !== sel.to) {
                selectedText = update.state.sliceDoc(sel.from, sel.to);
                selectionRange = { from: sel.from, to: sel.to };
              } else {
                selectedText = '';
                selectionRange = null;
              }
              updateDocumentContext({ selected_text: selectedText });

              // Typewriter scrolling in Zen Mode (center current line)
              if (isZenMode) {
                const head = sel.head;
                const line = update.view.lineBlockAt(head);
                const halfHeight = update.view.scrollDOM.clientHeight / 2;
                update.view.scrollDOM.scrollTop = Math.max(0, line.top - halfHeight);
              }
            }
          }),
        ],
        parent: editorElement,
      });

      editorView = view;
      view.scrollDOM.addEventListener('scroll', syncScrollEditorToPreview, { passive: true });
    }

    // Now that CodeMirror is mounted, load the restored tab if any
    if (restored && editorView) {
      loadTabContent(restored).catch(console.error);
    } else if (!currentFilePath) {
      renderMarkdown(rawMarkdown);
    }

    let lastOpenFileEvent: { path: string; timestamp: number } | null = null;

    // Check initial file passed via CLI or Open With
    invoke<string | null>('get_initial_file_path')
      .then(async (path) => {
        if (path) {
          lastOpenFileEvent = { path, timestamp: Date.now() };
          const parts = path.split('/');
          const name = parts[parts.length - 1] || 'document.md';
          await openFile({ name, path, is_dir: false });
        }
      })
      .catch((e) => console.warn('No initial file:', e));

    // Listen for single instance open-file events
    listen<string>('open-file', (event) => {
      if (event.payload) {
        const now = Date.now();
        if (
          lastOpenFileEvent &&
          lastOpenFileEvent.path === event.payload &&
          now - lastOpenFileEvent.timestamp < 500
        ) {
          return;
        }
        lastOpenFileEvent = { path: event.payload, timestamp: now };
        const parts = event.payload.split('/');
        const name = parts[parts.length - 1] || 'document.md';
        openFile({ name, path: event.payload, is_dir: false });
      }
    }).catch((e) => console.warn('Failed to listen to open-file event:', e));

    let unlistenWatcher: (() => void) | null = null;
    listen<WorkspaceChangesPayload>('workspace://file-changed', async (event) => {
      const changes = event.payload?.changes;
      if (!changes || changes.length === 0) return;

      if (workspacePath) {
        try {
          fileTree = await invoke<FileNode[]>('workspace_list_directory', { dirPath: workspacePath });
          applyTreeSort(fileTree);
        } catch (e) {
          console.warn('Cannot refresh tree on watcher event:', e);
        }
      }

      for (const change of changes) {
        for (const tab of getDocTabs()) {
          if (tab.isVault) continue;
          const tabMatches = tab.path === change.path ||
            (workspacePath && change.path.endsWith(tab.path)) ||
            (workspacePath && tab.path.endsWith(change.path));

          if (tabMatches) {
            if (!tab.isDirty) {
              try {
                const res = await invoke<WorkspaceFileContent>('workspace_read_file', { filePath: tab.path });
                setTabVersionStamp(tab.id, res.version_stamp);
                setTabChangedOnDisk(tab.id, false);
                noteContentCache.set(tab.path, {
                  content: res.content,
                  stamp: res.version_stamp,
                  mtime: Date.now(),
                });

                if (activeTabId === tab.id) {
                  rawMarkdown = res.content;
                  currentVersionStamp = res.version_stamp;
                  if (editorView) {
                    editorView.dispatch({
                      changes: { from: 0, to: editorView.state.doc.length, insert: res.content },
                    });
                  }
                }
              } catch (e) {
                console.warn(`Failed to reload clean tab ${tab.path}:`, e);
              }
            } else {
              setTabChangedOnDisk(tab.id, true);
            }
          }
        }
      }
    }).then((unlisten) => {
      unlistenWatcher = unlisten;
    }).catch((e) => console.warn('Failed to listen to workspace://file-changed:', e));

    loadBookmarks();
    const hasActiveWs = loadWorkspacesAndTemplates();

    if (page.url.searchParams.get('mode') === 'vault') {
      // Go through the sidebar panel: the panel/vault sync effect enters vault mode from it.
      // Setting isVaultMode directly left the panel on 'files', so the effect left vault
      // mode again at once and the Vault link opened the file tree.
      setActiveSidebarPanel('vault');
    } else if (!hasActiveWs) {
      // First launch without active workspace: start with clean empty workspace arena!
      fileTree = [];
      workspacePath = '';
      activeWorkspace = null;
    }

    updateDocumentContext({
      active_doc_path: currentFilePath,
      active_doc_title: currentDocTitle,
      active_doc_content: rawMarkdown,
      selected_text: '',
      is_vault_doc: isVaultMode,
    });

    const unregisterLeaveGuard = registerLeaveGuard(leaveCurrentDoc);

    return () => {
      unregisterLeaveGuard();
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('camark:reset-folder-root', onResetFolderRoot);
      unregisterApply();
      unregisterUndo();
      unregisterExporter();
      if (unlistenWatcher) unlistenWatcher();
      invoke('workspace_unwatch_directory').catch(() => {});
    };
  });

  // ---------------- Knowledge layer (backlinks, mentions, tags, switcher, graph, embeds)
  let knowledgeIndex = $state<NoteIndex | null>(null);
  let isIndexing = $state(false);
  let showKnowledge = $state(false);
  let showSwitcher = $state(false);
  let showGraph = $state(false);
  let recentPaths = $state<string[]>([]);
  let lightboxSrc = $state<string | null>(null);
  const noteContentCache = new Map<string, { mtime: number | undefined; content: string; stamp?: string }>();
  const mermaidSvgCache = new Map<string, string>();
  const MAX_INDEXED_NOTES = 3000;

  const currentNoteKey = $derived(currentFilePath ? noteKey(currentFilePath) : '');
  const currentNoteName = $derived(currentFilePath ? (currentFilePath.split('/').pop() ?? '') : '');
  const currentBacklinks = $derived(
    knowledgeIndex && currentNoteKey ? getBacklinks(knowledgeIndex, currentNoteKey) : []
  );
  const currentMentions = $derived(
    showKnowledge && knowledgeIndex && currentNoteKey ? findUnlinkedMentions(knowledgeIndex, currentNoteKey) : []
  );
  const tagList = $derived(
    knowledgeIndex
      ? [...knowledgeIndex.tags.entries()]
          .map(([tag, paths]) => ({ tag, paths }))
          .sort((a, b) => b.paths.length - a.paths.length || a.tag.localeCompare(b.tag))
      : []
  );
  const switcherItems = $derived(collectAllFiles(fileTree).map((n) => ({ name: n.name, path: n.path })));

  function collectAllFiles(nodes: FileNode[], out: FileNode[] = []): FileNode[] {
    for (const n of nodes) {
      if (n.is_dir) collectAllFiles(n.children ?? [], out);
      else out.push(n);
    }
    return out;
  }
  function findNodeByPath(nodes: FileNode[], path: string): FileNode | undefined {
    for (const n of nodes) {
      if (n.path === path) return n;
      if (n.is_dir && n.children) {
        const hit = findNodeByPath(n.children, path);
        if (hit) return hit;
      }
    }
    return undefined;
  }

  function rebuildIndexFromCache() {
    const inputs = [];
    for (const [path, v] of noteContentCache) {
      const content = path === currentFilePath ? rawMarkdown : v.content;
      inputs.push({ path, name: path.split('/').pop() ?? path, content });
    }
    knowledgeIndex = buildIndex(inputs);
  }

  let indexGeneration = 0;
  async function refreshKnowledgeIndex() {
    const gen = ++indexGeneration;
    const notes = collectNotes(fileTree).slice(0, MAX_INDEXED_NOTES);
    const alive = new Set(notes.map((n) => n.path));
    for (const k of [...noteContentCache.keys()]) if (!alive.has(k)) noteContentCache.delete(k);
    isIndexing = true;
    try {
      const stale = notes.filter((n) => noteContentCache.get(n.path)?.mtime !== n.modified_at || !noteContentCache.has(n.path));
      for (let i = 0; i < stale.length; i += 16) {
        const batch = stale.slice(i, i + 16);
        await Promise.all(
          batch.map(async (n) => {
            try {
              const res = await invoke<any>('workspace_read_file', { filePath: n.path });
              const content = typeof res === 'string' ? res : (res?.content ?? '');
              const stamp = typeof res === 'object' ? (res?.version_stamp ?? '') : '';
              noteContentCache.set(n.path, { mtime: n.modified_at, content, stamp });
            } catch {
              noteContentCache.delete(n.path);
            }
          })
        );
        if (gen !== indexGeneration) return;
      }
      rebuildIndexFromCache();
    } finally {
      if (gen === indexGeneration) isIndexing = false;
    }
  }

  function noteHeadings(name: string): string[] {
    const n = knowledgeIndex?.notes.get(noteKey(name));
    return n ? n.headings.map((h) => h.text) : [];
  }

  function jumpToLine(line: number) {
    if (!editorView) return;
    const doc = editorView.state.doc;
    const ln = doc.line(Math.min(Math.max(1, line + 1), doc.lines));
    editorView.dispatch({ selection: { anchor: ln.from }, scrollIntoView: true });
    editorView.focus();
  }

  async function openPathAtLine(path: string, line = 0, heading = '') {
    const node = findNodeByPath(fileTree, path) ?? { name: path.split('/').pop() ?? path, path, is_dir: false };
    await openFile(node);
    await tick();
    setTimeout(() => {
      let target = line;
      if (heading) {
        const h = parseNote(rawMarkdown).headings.find((x) => x.text.toLowerCase() === heading.toLowerCase());
        if (h) {
          target = h.line;
          previewElement?.querySelector(`#${CSS.escape(slugify(h.text))}`)?.scrollIntoView({ block: 'start' });
        }
      }
      if (target > 0 || heading) jumpToLine(target);
    }, 120);
  }

  /** Normalize a path without touching the filesystem (collapse . and ..). */
  function normalizeWorkspacePath(path: string): string {
    const parts = path.replace(/\\/g, '/').split('/');
    const out: string[] = [];
    for (const part of parts) {
      if (part === '..') out.pop();
      else if (part !== '.' && part !== '') out.push(part);
    }
    return (path.startsWith('/') ? '/' : '') + out.join('/');
  }

  /**
   * Resolve a relative/known file reference to an absolute workspace path.
   * Handles `sub/file.md`, `./file.md`, paths relative to the current file,
   * and a basename fallback.
   */
  function resolveWorkspaceFile(ref: string): string | null {
    const clean = ref.trim();
    if (!clean) return null;
    if (knownFilesSet.has(clean)) return clean;

    const dir = currentFilePath && !currentFilePath.startsWith('vault://') && currentFilePath.includes('/')
      ? currentFilePath.slice(0, currentFilePath.lastIndexOf('/'))
      : '';
    const candidates = dir ? [`${dir}/${clean}`, clean] : [clean];
    for (const candidate of candidates) {
      const normalized = normalizeWorkspacePath(candidate);
      if (knownFilesSet.has(normalized)) return normalized;
    }

    // The workspace tree may use absolute paths while the link is relative to
    // the workspace root; match the longest suffix.
    const suffix = `/${clean.replace(/^\.?\//, '')}`;
    for (const known of knownFilesSet) {
      if (known.endsWith(suffix)) return known;
    }
    return findNoteByName(clean.split('/').pop() ?? clean)?.path ?? null;
  }

  // Open a note referenced by its (possibly relative) link target name
  function openNoteByRelName(target: string) {
    const note = knowledgeIndex?.notes.get(noteKey(target));
    if (note) {
      openPathAtLine(note.path, 0, '');
    } else {
      // Fall back to basename search across the workspace
      const found = findNoteByName(target);
      if (found) openPathAtLine(found.path, 0, '');
      else showToast(t('editor.noteNotFound', { name: target }), 'error');
    }
  }

  // Open a note by its absolute/known path
  function openNoteByPath(path: string) {
    if (!path) return;
    openPathAtLine(path, 0, '');
  }

  async function writeNoteContent(path: string, content: string) {
    if (path === currentFilePath && editorView) {
      editorView.dispatch({ changes: { from: 0, to: editorView.state.doc.length, insert: content } });
    } else {
      const stamp = noteContentCache.get(path)?.stamp ?? '*';
      const newStamp = await invoke<string>('workspace_write_file', { filePath: path, content, expectedStamp: stamp });
      const prev = noteContentCache.get(path);
      noteContentCache.set(path, { mtime: prev?.mtime, content, stamp: newStamp });
    }
  }

  async function linkMention(m: Backlink) {
    const name = currentNoteName.replace(/\.(md|markdown)$/i, '');
    const content = m.sourcePath === currentFilePath ? rawMarkdown : (noteContentCache.get(m.sourcePath)?.content ?? '');
    const lines = content.split('\n');
    const esc = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const re = new RegExp(`(^|[^\\p{L}\\p{N}_\\[])(${esc})(?=$|[^\\p{L}\\p{N}_\\]])`, 'iu');
    if (!re.test(lines[m.line] ?? '')) return;
    lines[m.line] = lines[m.line].replace(re, (_all, pre: string, word: string) =>
      word === name ? `${pre}[[${name}]]` : `${pre}[[${name}|${word}]]`
    );
    try {
      await writeNoteContent(m.sourcePath, lines.join('\n'));
      rebuildIndexFromCache();
      showToast(t('editor.linkAdded', { name: m.sourceName }), 'success');
    } catch (e) {
      showToast(t('editor.linkWriteFailed', { name: m.sourceName, error: String(e) }), 'error');
    }
  }

  /** After renaming a note, rewrite [[old]] links everywhere (Obsidian "update links"). */
  async function updateLinksAfterRename(oldName: string, newName: string) {
    if (!/\.(md|markdown)$/i.test(oldName) || noteKey(oldName) === noteKey(newName)) return;
    let files = 0;
    let links = 0;
    const failed: string[] = [];
    for (const [path, v] of [...noteContentCache]) {
      const content = path === currentFilePath ? rawMarkdown : v.content;
      const r = renameLinksInContent(content, oldName, newName);
      if (r.count === 0) continue;
      try {
        await writeNoteContent(path, r.text);
        files++;
        links += r.count;
      } catch {
        failed.push(path.split('/').pop() ?? path);
      }
    }
    if (links > 0) showToast(t('editor.linksUpdated', { count: links, files }), 'success');
    if (failed.length) showToast(t('editor.linksUpdateFailed', { failed: failed.join(', ') }), 'error');
  }

  async function createNoteFromSwitcher(name: string) {
    const clean = name.replace(/[\\/:*?"<>|]/g, '-').replace(/\.md$/i, '');
    const base = workspacePath === '.' ? '' : workspacePath.replace(/\/+$/, '') + '/';
    const path = `${base}${clean}.md`;
    try {
      await invoke('workspace_create_file', { filePath: path });
      await loadDirectory(workspacePath);
      showSwitcher = false;
      await openFile({ name: `${clean}.md`, path, is_dir: false });
    } catch (e) {
      showToast(t('editor.noteCreateFailed', { error: String(e) }), 'error');
    }
  }

  async function fillNoteEmbeds() {
    if (!previewElement) return;
    const embeds = previewElement.querySelectorAll<HTMLElement>('.note-embed:not([data-filled])');
    for (const el of embeds) {
      el.dataset.filled = '1';
      const name = el.dataset.embed ?? '';
      const heading = el.dataset.heading ?? '';
      const note = knowledgeIndex?.notes.get(noteKey(name));
      if (!note) continue;
      const src = note.path === currentFilePath ? rawMarkdown : (noteContentCache.get(note.path)?.content ?? note.lines.join('\n'));
      const section = extractSection(src, heading);
      if (section === null) continue;
      try {
        const { html } = await renderMarkdownToHtml(section);
        const safe = DOMPurify.sanitize(html, { ADD_TAGS: ['span', 'div'], ADD_ATTR: ['data-wikilink', 'data-heading', 'data-embed'] });
        el.innerHTML = `<div class="note-embed-title"><a href="#" class="wikilink" data-wikilink="${escapeHtml(name)}" data-heading="${escapeHtml(heading)}">${escapeHtml(heading ? `${name} › ${heading}` : name)}</a></div><div class="note-embed-body">${safe}</div>`;
        el.classList.add('note-embed-filled');
      } catch {
        /* keep plain link */
      }
    }
  }

  async function copyAsRichText() {
    const html = previewElement?.innerHTML || renderedHtml;
    if (!html) return;
    try {
      const item = new ClipboardItem({
        'text/html': new Blob([`<meta charset="utf-8">${html}`], { type: 'text/html' }),
        'text/plain': new Blob([rawMarkdown], { type: 'text/plain' }),
      });
      await navigator.clipboard.write([item]);
      showToast(t('editor.richTextCopied'), 'success');
    } catch {
      await navigator.clipboard.writeText(rawMarkdown);
      showToast(t('editor.richTextFallback'), 'info');
    }
  }

  async function moveNodeToDir(srcPath: string, dirPath: string) {
    const node = findNodeByPath(fileTree, srcPath);
    if (!node || srcPath === dirPath || dirPath.startsWith(srcPath + '/')) return;
    if (getParentPath(srcPath) === dirPath) return;
    fileClipboard = { mode: 'cut', node };
    await handlePaste(dirPath);
  }

  // Re-index only when the file tree changes (untrack: typing must not trigger a re-index).
  $effect(() => {
    void fileTree;
    untrack(() => {
      refreshKnowledgeIndex();
    });
  });

  // Debounced preview render: typing no longer re-parses the whole document on every keystroke.
  let renderTimer: ReturnType<typeof setTimeout> | null = null;
  function scheduleRender() {
    if (renderTimer) clearTimeout(renderTimer);
    const delay = renderDelayMs(rawMarkdown.length, wordCount, perfSettings.prefs);
    renderTimer = setTimeout(() => {
      renderTimer = null;
      renderMarkdown(rawMarkdown);
    }, delay);
  }

  async function highlightPreviewCode() {
    if (!previewElement) return;
    const blocks = previewElement.querySelectorAll<HTMLElement>(
      '.code-block-wrapper code[class^="language-"]:not([data-hl])'
    );
    for (const block of blocks) {
      block.dataset.hl = '1';
      const lang = block.className.replace('language-', '');
      if (lang === 'mermaid' || lang === 'text') continue;
      try {
        const html = await highlightToHtml(block.textContent ?? '', lang);
        if (html !== null) block.innerHTML = html;
      } catch {
        /* unsupported or parser failed: keep plain text */
      }
    }
  }

  // Names of notes in the open workspace for [[wikilink]] autocomplete and click-through.
  function collectNotes(nodes: FileNode[], out: FileNode[] = []): FileNode[] {
    for (const n of nodes) {
      if (n.is_dir) collectNotes(n.children ?? [], out);
      else if (/\.(md|markdown)$/i.test(n.name)) out.push(n);
    }
    return out;
  }
  function noteNames(): string[] {
    return collectNotes(fileTree).map((n) => n.name.replace(/\.(md|markdown)$/i, ''));
  }
  function findNoteByName(name: string): FileNode | undefined {
    const wanted = name.trim().toLowerCase();
    return collectNotes(fileTree).find(
      (n) => n.name.replace(/\.(md|markdown)$/i, '').toLowerCase() === wanted
    );
  }

  function isInputLikeTarget(t: EventTarget | null): boolean {
    const el = t as HTMLElement | null;
    return Boolean(el?.closest('input, textarea'));
  }

  async function renderMarkdown(content: string) {
    try {
      if (isHtmlFile(currentFilePath)) {
        return;
      }

      if (isSvgFile(currentFilePath)) {
        renderedSvgHtml = DOMPurify.sanitize(content, {
          USE_PROFILES: { svg: true, svgFilters: true },
        });
        return;
      }

      if (!isMarkdownFile(currentFilePath)) {
        const ext = (currentFilePath?.split('.').pop() || 'text').toLowerCase();
        const encoded = encodeURIComponent(content);
        renderedHtml = DOMPurify.sanitize(
          `
          <div class="code-block-wrapper" data-lang="${ext}">
            <div class="code-block-header">
              <span class="code-lang-pill">${ext}</span>
              <button type="button" class="code-copy-btn" data-code="${encoded}">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z"/></svg>
                ${t('common.copy')}
              </button>
            </div>
            <pre><code class="language-${ext}">${escapeHtml(content)}</code></pre>
          </div>
        `,
          {
            ADD_TAGS: ['button', 'span', 'div', 'svg', 'path', 'pre', 'code'],
            ADD_ATTR: [
              'data-lang',
              'data-code',
              'type',
              'd',
              'stroke',
              'fill',
              'viewBox',
              'stroke-width',
              'stroke-linecap',
              'stroke-linejoin',
            ],
          }
        );
        if (previewContainer) previewContainer.innerHTML = renderedHtml;
        return;
      }

      // Frontmatter, footnotes, callouts, wikilinks and math are handled in markdownRender.ts.
      // CommonMark soft breaks by default; opt back into <br> with localStorage camark_soft_breaks=true.
      const softBreaks =
        typeof localStorage !== 'undefined' && localStorage.getItem('camark_soft_breaks') === 'true';
      const coordinator = getRenderCoordinator();
      const res = await coordinator.render(content, {
        breaks: softBreaks,
        knownFiles: knownFilesSet,
        currentFilePath: currentFilePath,
        assetBaseDir: activeDocBaseDir,
        imageResolver: convertFileSrc,
      });
      if (res.isStale) {
        return;
      }
      renderedHtml = res.html;
      if (res.error) {
        // Surface render failure instead of leaving the preview blank.
        renderedHtml = `<div class="my-4 p-3 rounded-lg border border-rose-500/40 bg-rose-500/10 text-rose-600 dark:text-rose-400 text-xs font-mono">${escapeHtml('Preview render failed: ' + res.error)}</div>`;
      }
      if (previewContainer) {
        if (res.error) {
          // Always surface the failure in the visible pane; otherwise the
          // container would keep whatever was there before (or stay empty).
          previewContainer.innerHTML = renderedHtml;
        } else if (res.blocks && res.blocks.length > 0) {
          patchDomPreview(previewContainer, res.blocks);
        } else {
          // Container already bound (Svelte removed the first-paint {@html}),
          // but no per-block payload arrived — fall back to a full innerHTML
          // so the preview never silently goes blank.
          previewContainer.innerHTML = renderedHtml;
        }
      }

      // 3. Render Mermaid blocks on next tick (lazy-load mermaid only if needed)
      setTimeout(async () => {
        void highlightPreviewCode();
        void fillNoteEmbeds();
        if (previewElement) {
          const mermaidBlocks = previewElement.querySelectorAll<HTMLElement>('code.language-mermaid:not([data-rendered])');
          if (mermaidBlocks.length > 0) {
            await ensureMermaidInitialized();
            const m = await getMermaid();
            mermaidBlocks.forEach(async (block) => {
              block.dataset.rendered = '1';
              const code = block.textContent || '';
              const cacheKey = hashString(mermaidThemeNow() + code);
              const id = `mermaid-svg-${cacheKey}`;
              try {
                // Cache by source: unchanged diagrams are not re-rendered on every edit.
                let safeSvg = mermaidSvgCache.get(cacheKey);
                if (!safeSvg) {
                  const { svg } = await m.render(id, code);
                  safeSvg = DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true, svgFilters: true }, ADD_TAGS: ['foreignObject'], HTML_INTEGRATION_POINTS: { foreignobject: true } });
                  if (mermaidSvgCache.size > 100) mermaidSvgCache.clear();
                  mermaidSvgCache.set(cacheKey, safeSvg);
                }
                const container = document.createElement('div');
                container.id = `mermaid-container-${cacheKey}`;
                container.dataset.mermaidHash = cacheKey;
                container.dataset.mermaidSrc = code;
                container.className = 'my-4 flex justify-center overflow-x-auto';
                container.innerHTML = safeSvg;
                block.parentElement?.replaceWith(container);
              } catch (err: any) {
                console.error('Mermaid render error:', err);
                // 1. Remove any stray error elements injected by mermaid into document.body
                const stray1 = document.getElementById(id);
                const stray2 = document.getElementById(`d${id}`);
                if (stray1) stray1.remove();
                if (stray2) stray2.remove();
                // Also query any stray mermaid error containers in body
                document.querySelectorAll('body > [id^="dmermaid-"], body > [id^="mermaid-"]').forEach(el => el.remove());

                // 2. Render a clean, scoped error card INSIDE the markdown preview pane
                const errContainer = document.createElement('div');
                errContainer.className = 'my-4 p-3 rounded-lg border border-amber-500/30 bg-amber-500/10 text-amber-300 text-xs font-mono select-text';
                const errMsg = err?.message || err?.str || String(err) || 'Syntax error in Mermaid diagram';
                errContainer.innerHTML = `
                  <div class="flex items-center gap-2 font-semibold text-amber-400 mb-1">
                    <span>⚠️ ${t('ui.page.mermaidInvalid')}</span>
                  </div>
                  <div class="text-[11px] opacity-80 whitespace-pre-wrap font-mono mb-2">${errMsg.replace(/</g, '&lt;').replace(/>/g, '&gt;')}</div>
                  <details class="cursor-pointer text-[10px] text-neutral-400">
                    <summary class="hover:text-neutral-200">${t('ui.page.mermaidSource')}</summary>
                    <pre class="mt-2 p-2 bg-neutral-900/80 rounded border border-neutral-800 overflow-x-auto text-neutral-300">${code.replace(/</g, '&lt;').replace(/>/g, '&gt;')}</pre>
                  </details>
                `;
                block.parentElement?.replaceWith(errContainer);
              }
            });
          }
        }
      }, 50);
    } catch (e) {
      console.error('Markdown rendering failed:', e);
    }
  }

  // Render comparison document B into markdown HTML (mirrors renderMarkdown pipeline,
  // but for the split/compare pane).
  async function renderCompareHtml(content: string) {
    if (!content) {
      compareHtml = '';
      return;
    }
    try {
      const coordinator = getRenderCoordinator();
      const res = await coordinator.render(content, {
        breaks: false,
        knownFiles: knownFilesSet,
        currentFilePath: currentFilePath,
      });
      if (res.isStale) return;
      compareHtml = DOMPurify.sanitize(res.html, {
        ADD_TAGS: ['button', 'span', 'div', 'svg', 'path'],
        ADD_ATTR: ['data-lang', 'data-code', 'type', 'd', 'stroke', 'fill', 'viewBox', 'stroke-width', 'stroke-linecap', 'stroke-linejoin'],
      });
    } catch (e) {
      console.error('Failed to render comparison document:', e);
      compareHtml = `<pre>${escapeHtml(content)}</pre>`;
    }
  }

  async function loadDirectory(path: string, _pushToHistory: boolean = true) {
    workspacePath = path;
    if (typeof localStorage !== 'undefined' && path) {
      localStorage.setItem('camark_last_workspace_path', path);
    }
    if (_pushToHistory && path !== folderNavHistory[folderNavHistory.length - 1]) {
      // truncate forward history, push current
      folderNavHistory = [...folderNavHistory, path];
      if (folderNavHistory.length > 50) folderNavHistory = folderNavHistory.slice(-50);
      localStorage.setItem('camark_folder_nav_history', JSON.stringify(folderNavHistory));
    }
    try {
      fileTree = await invoke<FileNode[]>('workspace_list_directory', { dirPath: path });
      applyTreeSort(fileTree);
      if (path && path !== '.') {
        invoke('workspace_watch_directory', { dirPath: path }).catch((e) => {
          console.warn('Failed to start file watcher:', e);
        });
      }
    } catch (e) {
      console.warn('Cannot list directory:', e);
    }
  }

  async function navigateToFolder(path: string) {
    if (!path || path === workspacePath) return;
    await loadDirectory(path, true);
  }

  function navigateBack() {
    if (folderNavHistory.length <= 1) return;
    folderNavHistory = folderNavHistory.slice(0, -1);
    const prev = folderNavHistory[folderNavHistory.length - 1];
    loadDirectory(prev, false);
  }

  function navigateForward() {
    // forward history not tracked (single-stack); no-op reserved
  }

  function goUpFolder() {
    if (!workspacePath || workspacePath === '.' || workspacePath === '/') return;
    const clean = workspacePath.replace(/\/+$/, '');
    const parent = clean.includes('/') ? clean.substring(0, clean.lastIndexOf('/')) : '.';
    loadDirectory(parent, true);
  }

  // Breadcrumb segments from current workspacePath
  const folderBreadcrumb = $derived<string[]>(
    (workspacePath && workspacePath !== '.')
      ? workspacePath.replace(/\/+$/, '').split('/').filter(Boolean)
      : []
  );
  const canGoUp = $derived(!!workspacePath && workspacePath !== '.' && workspacePath !== '/');
  const canGoBack = $derived(folderNavHistory.length > 1);

  function loadWorkspacesAndTemplates(): boolean {
    if (typeof localStorage === 'undefined') return false;
    try {
      const rawWs = localStorage.getItem('camark_custom_workspaces');
      if (rawWs) {
        customWorkspaces = JSON.parse(rawWs);
      }
      const rawTmpl = localStorage.getItem('camark_custom_formations');
      if (rawTmpl) {
        customTemplates = JSON.parse(rawTmpl);
      }
      const rawActive = localStorage.getItem('camark_active_workspace_id');
      if (rawActive && customWorkspaces.length > 0) {
        const found = customWorkspaces.find((w) => w.id === rawActive);
        if (found) {
          openCustomWorkspace(found, false);
          return true;
        }
      }
    } catch (e) {
      console.warn('Failed to load workspaces:', e);
    }
    return false;
  }

  function saveCustomWorkspaces(list: CustomWorkspace[]) {
    customWorkspaces = list;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('camark_custom_workspaces', JSON.stringify(list));
    }
  }

  function createNewEmptyWorkspace() {
    activeWorkspace = {
      id: `ws_${Date.now()}`,
      name: 'Untitled Workspace',
      folders: [],
      favoritePaths: []
    };
    multiRootFolders = [];
    multiRootTrees = [];
    workspacePath = '';
    invoke('workspace_unwatch_directory').catch(() => {});
    showToast(t('editor.workspaceCreatedEmpty'), 'info');
  }

  async function addFolderToCurrentWorkspace() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: t('editor.selectFolderForWorkspace'),
      });
      if (selected && typeof selected === 'string') {
        const clean = selected.replace(/\/+$/, '');
        if (multiRootFolders.includes(clean)) {
          showToast(t('editor.folderAlreadyInWorkspace'), 'info');
          return;
        }
        multiRootFolders = [...multiRootFolders, clean];
        if (!activeWorkspace) {
          activeWorkspace = {
            id: `ws_${Date.now()}`,
            name: clean.split('/').filter(Boolean).pop() || 'Workspace',
            folders: [clean],
            favoritePaths: []
          };
        } else {
          activeWorkspace.folders = multiRootFolders;
        }
        await refreshMultiRootTrees();
        persistActiveWorkspace();
        showToast(t('editor.folderAddedToWorkspace'), 'success');
      }
    } catch (e) {
      console.warn('Failed to add folder to workspace:', e);
    }
  }

  function removeFolderFromCurrentWorkspace(pathToRemove: string) {
    multiRootFolders = multiRootFolders.filter((f) => f !== pathToRemove);
    if (activeWorkspace) {
      activeWorkspace.folders = multiRootFolders;
    }
    refreshMultiRootTrees();
    persistActiveWorkspace();
    showToast(t('editor.folderRemovedFromWorkspace'), 'info');
  }

  async function refreshMultiRootTrees() {
    if (multiRootFolders.length === 0) {
      multiRootTrees = [];
      fileTree = [];
      return;
    }
    const trees: FileNode[] = [];
    for (const folder of multiRootFolders) {
      try {
        const children = await invoke<FileNode[]>('workspace_list_directory', { dirPath: folder });
        const folderName = folder.split('/').filter(Boolean).pop() || folder;
        trees.push({
          name: folderName,
          path: folder,
          is_dir: true,
          children,
          size_bytes: undefined,
          modified_at: undefined,
        });
      } catch (e) {
        console.warn(`Failed to list root folder ${folder}:`, e);
      }
    }
    multiRootTrees = trees;
    fileTree = trees;
    applyTreeSort(fileTree);
  }

  function persistActiveWorkspace() {
    if (!activeWorkspace) return;
    const idx = customWorkspaces.findIndex((w) => w.id === activeWorkspace!.id);
    if (idx >= 0) {
      customWorkspaces[idx] = { ...activeWorkspace };
    } else {
      customWorkspaces = [...customWorkspaces, { ...activeWorkspace }];
    }
    saveCustomWorkspaces(customWorkspaces);
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('camark_active_workspace_id', activeWorkspace.id);
    }
  }

  function openCustomWorkspace(ws: CustomWorkspace, toast: boolean = true) {
    activeWorkspace = { ...ws };
    multiRootFolders = [...ws.folders];
    expandedDirs = new Set(ws.folders);
    refreshMultiRootTrees();
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('camark_active_workspace_id', ws.id);
    }
    if (toast) {
      showToast(t('editor.workspaceLoaded', { name: ws.name }), 'success');
    }
  }

  function deleteCustomWorkspace(wsId: string) {
    customWorkspaces = customWorkspaces.filter((w) => w.id !== wsId);
    saveCustomWorkspaces(customWorkspaces);
    if (activeWorkspace?.id === wsId) {
      activeWorkspace = null;
      multiRootFolders = [];
      multiRootTrees = [];
      fileTree = [];
      if (typeof localStorage !== 'undefined') {
        localStorage.removeItem('camark_active_workspace_id');
      }
    }
    showToast(t('editor.workspaceDeleted'), 'info');
  }

  function saveCurrentWorkspaceAs(name: string) {
    const trimmed = name.trim();
    if (!trimmed) return;
    const wsId = activeWorkspace?.id || `ws_${Date.now()}`;
    const ws: CustomWorkspace = {
      id: wsId,
      name: trimmed,
      folders: [...multiRootFolders],
      favoritePaths: activeWorkspace?.favoritePaths || []
    };
    activeWorkspace = ws;
    persistActiveWorkspace();
    showSaveWorkspaceModal = false;
    showToast(t('editor.workspaceSaved', { name: trimmed }), 'success');
  }

  function pinNodeToFavorites(node: FileNode) {
    if (!activeWorkspace) {
      activeWorkspace = {
        id: `ws_${Date.now()}`,
        name: 'My Workspace',
        folders: [...multiRootFolders],
        favoritePaths: []
      };
    }
    if (activeWorkspace.favoritePaths.some((f) => f.path === node.path)) {
      showToast(t('editor.favoriteAlready', { name: node.name }), 'info');
      return;
    }
    activeWorkspace.favoritePaths = [
      ...activeWorkspace.favoritePaths,
      { path: node.path, name: node.name, is_dir: node.is_dir }
    ];
    persistActiveWorkspace();
    showToast(t('editor.favoritePinned', { name: node.name }), 'success');
  }

  function unpinFavorite(path: string) {
    if (!activeWorkspace) return;
    activeWorkspace.favoritePaths = activeWorkspace.favoritePaths.filter((f) => f.path !== path);
    persistActiveWorkspace();
    showToast(t('editor.favoriteUnpinned'), 'info');
  }

  async function saveNewCustomTemplate() {
    if (!(await invoke('verify_pro_feature', { feature: 'custom_template' }).then(() => true).catch(() => false))) {
      showToast(t('editor.proExclusiveNotice'), 'error');
      return;
    }
    const title = newTemplateTitle.trim();
    if (!title) return;
    const folders = newTemplateFoldersText
      .split('\n')
      .map((s) => s.trim())
      .filter(Boolean);
    if (folders.length === 0) {
      showToast(t('editor.templateNeedFolders'), 'error');
      return;
    }
    const tmpl: FolderFormationTemplate = {
      id: `tmpl_${Date.now()}`,
      title,
      description: newTemplateDesc.trim() || 'Custom user formation',
      folders,
      isCustom: true
    };
    customTemplates = [...customTemplates, tmpl];
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('camark_custom_formations', JSON.stringify(customTemplates));
    }
    showCreateTemplateModal = false;
    newTemplateTitle = '';
    newTemplateDesc = '';
    newTemplateFoldersText = '';
    showToast(t('editor.folderTemplateSaved', { name: title }), 'success');
  }
  function loadBookmarks() {
    if (typeof localStorage === 'undefined') return;
    try {
      const raw = localStorage.getItem('camark_folder_bookmarks');
      if (raw) {
        folderBookmarks = JSON.parse(raw);
      }
    } catch (e) {
      console.warn('Failed to parse bookmarks:', e);
    }
  }

  function saveBookmarks(list: FolderBookmark[]) {
    folderBookmarks = list;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('camark_folder_bookmarks', JSON.stringify(list));
    }
  }

  function bookmarkCurrentFolder() {
    if (!workspacePath || workspacePath === '.') return;
    const clean = workspacePath.replace(/\/+$/, '');
    const folderName = clean.split('/').filter(Boolean).pop() || clean;
    if (folderBookmarks.some((b) => b.path === clean)) {
      showToast(t('editor.folderAlreadyBookmarked', { name: folderName }), 'info');
      return;
    }
    const updated = [
      ...folderBookmarks,
      {
        id: `bm_${Date.now()}`,
        name: folderName,
        path: clean,
      },
    ];
    saveBookmarks(updated);
    showToast(t('editor.folderBookmarkedSuccess', { name: folderName }), 'success');
  }

  function removeBookmark(id: string, e?: MouseEvent) {
    e?.stopPropagation();
    const updated = folderBookmarks.filter((b) => b.id !== id);
    saveBookmarks(updated);
    showToast(t('editor.bookmarkRemoved'), 'info');
  }

  async function applyFolderFormation(template: FolderFormationTemplate) {
    if (!workspacePath) return;
    try {
      const baseDir = workspacePath === '.' ? '' : workspacePath.replace(/\/+$/, '') + '/';
      for (const f of template.folders) {
        const fullDir = `${baseDir}${f}`;
        await invoke('workspace_create_directory', { dirPath: fullDir });
      }
      await loadDirectory(workspacePath);
      showFormationModal = false;
      showToast(t('editor.templateApplied'), 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function navigateUp() {
    if (workspacePath === '.' || !workspacePath) {
      // Already at root or relative root, attempt to query canonical parent or keep dot
      return;
    }
    const cleanPath = workspacePath.replace(/\/+$/, '');
    const lastSlash = cleanPath.lastIndexOf('/');
    if (lastSlash === -1) {
      await loadDirectory('.');
    } else if (lastSlash === 0) {
      await loadDirectory('/');
    } else {
      const parent = cleanPath.substring(0, lastSlash);
      await loadDirectory(parent);
    }
  }

  async function openWorkspaceFolder() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: t('editor.selectWorkspaceFolder'),
      });
      if (selected && typeof selected === 'string') {
        await loadDirectory(selected);
      }
    } catch (e) {
      console.warn('Failed to select folder:', e);
    }
  }

  interface DocSnapshot {
    path: string;
    title: string;
    content: string;
    tabId: string | null;
  }

  /** Tab of the document in the editor. Not always the active tab: that one may still be loading. */
  function editorTabId(): string | null {
    return tabs.find((t) => t.path === currentFilePath)?.id ?? null;
  }

  async function writeVaultDoc(doc: DocSnapshot) {
    if (!isVaultUnlocked) throw new Error(t('editor.saveVaultLocked'));
    const docId = doc.path.replace('vault://', '');
    const title = doc.title.replace(/^🔒\s*/, '');
    await invoke('vault_save_document', {
      input: { id: docId, title, content: doc.content, tags: [] },
      callerProfileId: 'default',
    });
    const existing = vaultDocs.find((d) => String(d.id) === String(docId));
    if (existing) {
      existing.content = doc.content;
      existing.title = title;
    }
  }

  async function writeWorkspaceDoc(doc: DocSnapshot) {
    const newStamp = await invoke<string>('workspace_write_file', {
      filePath: doc.path,
      content: doc.content,
      expectedStamp: (doc.tabId && getTabVersionStamp(doc.tabId)) || currentVersionStamp,
    });
    if (currentFilePath === doc.path) currentVersionStamp = newStamp;
    if (doc.tabId) {
      setTabVersionStamp(doc.tabId, newStamp);
      setTabChangedOnDisk(doc.tabId, false);
    }
    if (/\.(md|markdown)$/i.test(doc.path)) {
      noteContentCache.set(doc.path, { mtime: noteContentCache.get(doc.path)?.mtime, content: doc.content, stamp: newStamp });
      rebuildIndexFromCache();
    }
  }

  // Shown once per problem: autosave retries on every edit and would repeat the same toast.
  let lastSaveError = '';

  function handleSaveError(doc: DocSnapshot, e: any) {
    console.error('Save failed:', e);
    if (doc.tabId) setDirty(doc.tabId, true);
    const isConflict = e?.kind === 'Conflict' || (typeof e === 'string' && e.includes('Conflict'));
    if (isConflict) {
      conflictModal = {
        open: true,
        filePath: doc.path,
        fileName: doc.title,
        currentDiskStamp: e?.current_stamp || e?.payload?.current_stamp || '',
        myContent: doc.content,
      };
      showToast(t('editor.conflictAutoSaveBlocked'), 'error');
      return;
    }
    const message = t('editor.saveFailed', { name: doc.title, error: String(e?.message || e) });
    if (message !== lastSaveError) showToast(message, 'error');
    lastSaveError = message;
  }

  const docSaver = createDocSaver<DocSnapshot>({
    delayMs: 600,
    snapshot: () =>
      // PDF and Office tabs only show a placeholder in the editor; never write that to the file.
      !currentFilePath || isPdfFile(currentFilePath) || isOfficeFile(currentFilePath)
        ? null
        : { path: currentFilePath, title: currentDocTitle, content: rawMarkdown, tabId: editorTabId() },
    write: async (doc) => {
      isSaving = true;
      try {
        await (doc.path.startsWith('vault://') ? writeVaultDoc(doc) : writeWorkspaceDoc(doc));
      } finally {
        setTimeout(() => {
          isSaving = false;
        }, 300);
      }
    },
    onSaved: (doc, clean) => {
      lastSaveError = '';
      if (clean && doc.tabId) setDirty(doc.tabId, false);
    },
    onError: handleSaveError,
  });

  /**
   * Call before the editor drops its document. False means stay: the text could not be saved
   * and the user did not choose to lose it.
   */
  async function leaveCurrentDoc(): Promise<boolean> {
    const mayGo = await docSaver.leave(async () => {
      if (conflictModal.open) return false; // that dialog already asks what to do
      return confirmModal(
        t('editor.unsavedMessage', { name: currentDocTitle }),
        t('editor.unsavedTitle'),
        true,
        t('editor.unsavedDiscard'),
        t('editor.unsavedStay')
      );
    });
    const tabId = editorTabId();
    if (mayGo && tabId) setDirty(tabId, false);
    return mayGo;
  }

  /** The editor's document now matches the disk, or its text was stored elsewhere. */
  function markEditorDocSaved() {
    docSaver.discard();
    const tabId = editorTabId();
    if (tabId) setDirty(tabId, false);
  }

  function isEditorDocInside(path: string): boolean {
    return (
      currentFilePath !== null &&
      (currentFilePath === path || currentFilePath.startsWith(`${path}/`) || currentFilePath.startsWith(`${path}\\`))
    );
  }

  // Settings and the other pages unmount the editor.
  beforeNavigate((navigation) => {
    if (navigation.willUnload || !navigation.to || !docSaver.pending) return;
    const { url } = navigation.to;
    navigation.cancel();
    void leaveCurrentDoc().then((mayGo) => {
      if (mayGo) void goto(url);
    });
  });

  let currentVersionStamp = $state<string>('');
  let conflictModal = $state<{
    open: boolean;
    filePath: string;
    fileName: string;
    currentDiskStamp: string;
    myContent: string;
  }>({
    open: false,
    filePath: '',
    fileName: '',
    currentDiskStamp: '',
    myContent: '',
  });

  async function resolveConflictKeepMine() {
    if (!conflictModal.filePath) return;
    try {
      const stampToUse = conflictModal.currentDiskStamp || '*';
      const newStamp = await invoke<string>('workspace_write_file', {
        filePath: conflictModal.filePath,
        content: conflictModal.myContent,
        expectedStamp: stampToUse,
      });
      currentVersionStamp = newStamp;
      if (activeTabId) {
        setTabVersionStamp(activeTabId, newStamp);
        setDirty(activeTabId, false);
        setTabChangedOnDisk(activeTabId, false);
      }
      docSaver.discard();
      conflictModal.open = false;
      showToast(t('editor.conflictKeptMineSuccess'), 'success');
    } catch (e: any) {
      showToast(`Overwrite failed: ${e?.message || e}`, 'error');
    }
  }

  async function resolveConflictTakeTheirs() {
    if (!conflictModal.filePath) return;
    try {
      const res = await invoke<any>('workspace_read_file', { filePath: conflictModal.filePath });
      const newContent = typeof res === 'string' ? res : (res?.content ?? '');
      const stamp = typeof res === 'object' ? (res?.version_stamp ?? '') : '';
      currentVersionStamp = stamp;
      rawMarkdown = newContent;
      if (activeTabId) {
        setTabVersionStamp(activeTabId, stamp);
        setDirty(activeTabId, false);
        setTabChangedOnDisk(activeTabId, false);
      }
      if (editorView) {
        editorView.dispatch({
          changes: { from: 0, to: editorView.state.doc.length, insert: newContent },
        });
      }
      renderMarkdown(newContent);
      markEditorDocSaved();
      conflictModal.open = false;
      showToast(t('editor.conflictReloadedSuccess'), 'info');
    } catch (e: any) {
      showToast(`Reload failed: ${e?.message || e}`, 'error');
    }
  }

  async function resolveConflictSaveCopy() {
    if (!conflictModal.filePath) return;
    try {
      const now = new Date();
      const yyyy = now.getFullYear();
      const mm = String(now.getMonth() + 1).padStart(2, '0');
      const dd = String(now.getDate()).padStart(2, '0');
      const hh = String(now.getHours()).padStart(2, '0');
      const min = String(now.getMinutes()).padStart(2, '0');
      const dateStr = `${yyyy}-${mm}-${dd} ${hh}${min}`;

      const origPath = conflictModal.filePath;
      const lastSlash = origPath.lastIndexOf('/');
      const dir = lastSlash >= 0 ? origPath.substring(0, lastSlash) : '';
      const origName = conflictModal.fileName;
      const baseName = origName.replace(/\.(md|markdown)$/i, '');
      const ext = origName.includes('.') ? origName.substring(origName.lastIndexOf('.')) : '.md';
      const copyName = `${baseName} (konflik ${dateStr})${ext}`;
      const copyPath = dir ? `${dir}/${copyName}` : copyName;

      await invoke('workspace_create_file', { filePath: copyPath });
      await invoke('workspace_write_file', {
        filePath: copyPath,
        content: conflictModal.myContent,
        expectedStamp: '*',
        lineEndingsFrom: origPath,
      });

      markEditorDocSaved();
      conflictModal.open = false;
      showToast(t('editor.conflictSavedCopySuccess', { copyName }), 'success');
      if (workspacePath) {
        fileTree = await invoke<FileNode[]>('workspace_list_directory', { dirPath: workspacePath });
      }
      await openFile({ name: copyName, path: copyPath, is_dir: false });
    } catch (e: any) {
      showToast(`Save copy failed: ${e?.message || e}`, 'error');
    }
  }

  async function loadTabContent(tab: DocTab) {
    // Skip if same file already loaded
    if (currentFilePath === tab.path && editorView && editorView.state.doc.length > 0) {
      // Already showing this file — just make sure scroll is at top
      editorView.dispatch({ effects: EditorView.scrollIntoView(0, { y: 'start' }) });
      return;
    }

    isLoadingTabDoc = true;
    try {
      if (tab.isVault) {
      const docId = tab.path.replace('vault://', '');
      if (!isVaultUnlocked) {
        await enterVaultMode();
        return;
      }
      if (!vaultDocs.find((d) => String(d.id) === String(docId))) {
        vaultDocs = await invoke<any[]>('vault_list_documents', { callerProfileId: 'default' });
      }
      const doc = vaultDocs.find((d) => String(d.id) === String(docId));
      const content = doc?.content ?? '';
      currentFilePath = tab.path;
      currentDocTitle = tab.title;
      rawMarkdown = content;
      await tick();
      if (editorView) {
        // First: update doc without language reconfigure so gutters stay in sync
        editorView.dispatch({
          changes: { from: 0, to: editorView.state.doc.length, insert: content },
        });
        // Second: reconfigure language on separate update so fold-gutter resets
        const langExt = await getLanguageExtension(tab.title || tab.path);
        editorView.dispatch({
          effects: languageCompartment.reconfigure(langExt),
        });
        editorView.dispatch({ effects: EditorView.scrollIntoView(0, { y: 'start' }) });
      }
      renderMarkdown(content);
      updateDocumentContext({
        active_doc_path: tab.path,
        active_doc_title: tab.title,
        active_doc_content: content,
        selected_text: '',
        is_vault_doc: tab.isVault,
      });
    } else {
      try {
        let content: string;
        binaryPreviewData = '';
        binaryPreviewMime = '';
        if (isPdfFile(tab.path)) {
          const b64 = await invoke<string>('workspace_read_file_base64', { filePath: tab.path });
          binaryPreviewData = `data:application/pdf;base64,${b64}`;
          binaryPreviewMime = 'application/pdf';
          content = `📄 ${tab.title}`;
        } else if (isOfficeFile(tab.path)) {
          const b64 = await invoke<string>('workspace_read_file_base64', { filePath: tab.path });
          binaryPreviewData = `data:application/octet-stream;base64,${b64}`;
          binaryPreviewMime = 'application/octet-stream';
          content = `📄 ${tab.title}`;
        } else {
          const res = await invoke<any>('workspace_read_file', { filePath: tab.path });
          content = typeof res === 'string' ? res : (res?.content ?? '');
          const stamp = typeof res === 'object' ? (res?.version_stamp ?? '') : '';
          currentVersionStamp = stamp;
          if (tab.id) setTabVersionStamp(tab.id, stamp);
        }
        currentFilePath = tab.path;
        currentDocTitle = tab.title;
        rawMarkdown = content;
        await tick();
        if (editorView) {
          if (binaryPreviewMime) {
            // Hide raw base64 in CodeMirror — show only tab title for binary docs
            editorView.dispatch({
              changes: { from: 0, to: editorView.state.doc.length, insert: content },
            });
          } else {
            // First: update doc without language reconfigure so gutters stay in sync
            editorView.dispatch({
              changes: { from: 0, to: editorView.state.doc.length, insert: content },
            });
            // Second: reconfigure language on separate update so fold-gutter resets
            const langExt = await getLanguageExtension(tab.title || tab.path);
            editorView.dispatch({
              effects: languageCompartment.reconfigure(langExt),
            });
            editorView.dispatch({ effects: EditorView.scrollIntoView(0, { y: 'start' }) });
          }
        }
        if (!binaryPreviewMime) {
          renderMarkdown(content);
        }
        updateDocumentContext({
          active_doc_path: tab.path,
          active_doc_title: tab.title,
          active_doc_content: content,
          selected_text: '',
          is_vault_doc: false,
        });
      } catch (e) {
        console.error('Failed reading tab file:', e);
      }
    }
  } finally {
    isLoadingTabDoc = false;
    setDirty(tab.id, false);
  }
}

  async function toggleSplitCompare(tabId?: string) {
    const targetTabId = tabId ?? compareTabId ?? tabs.find((t) => t.id !== activeTabId && t.id !== getActiveTab()?.id)?.id;
    if (isCompareMode && !tabId) {
      // Turn off compare mode entirely
      isCompareMode = false;
      compareTabId = null;
      compareContent = '';
      compareTitle = '';
      return;
    }
    const targetTab = tabs.find((t) => t.id === targetTabId);
    if (!targetTab || targetTab.id === activeTabId) {
      showToast(t('editor.chooseSecondDoc'), 'info');
      return;
    }
    isCompareMode = true;
    compareTabId = targetTab.id;
    compareTitle = targetTab.title;
    compareHtml = '';
    try {
      if (targetTab.isVault) {
        const docs = await invoke<any[]>('vault_list_documents', { callerProfileId: 'default' });
        const doc = docs.find((d) => String(d.id) === String(targetTab.id.replace('vault://', '')));
        compareContent = doc?.content || '';
        await renderCompareHtml(compareContent);
      } else if (isPdfFile(targetTab.path) || isOfficeFile(targetTab.path)) {
        const b64 = await invoke<string>('workspace_read_file_base64', { filePath: targetTab.path });
        const mime = targetTab.path.toLowerCase().endsWith('.pdf') ? 'application/pdf' : 'application/octet-stream';
        compareContent = `data:${mime};base64,${b64}`;
      } else {
        const res = await invoke<any>('workspace_read_file', { filePath: targetTab.path });
        compareContent = typeof res === 'string' ? res : (res?.content ?? '');
        await renderCompareHtml(compareContent);
      }
      setViewMode('preview');
    } catch (e) {
      console.warn('Failed to load comparison document:', e);
      showToast(t('editor.compareLoadFailed', { error: String(e) }), 'error');
    }
  }

  async function handleSelectTab(id: string) {
    const target = tabs.find((t) => t.id === id);
    if (!target) return;
    if (target.path !== currentFilePath && !(await leaveCurrentDoc())) return;
    setActiveTab(id);
    await loadTabContent(target);
  }

  // Tab Context Menu State
  let tabContextMenu = $state<{
    open: boolean;
    x: number;
    y: number;
    tab: DocTab | null;
  }>({
    open: false,
    x: 0,
    y: 0,
    tab: null,
  });

  function handleTabContextMenu(e: MouseEvent, tab: DocTab) {
    e.preventDefault();
    e.stopPropagation();
    const menuWidth = 220;
    const menuHeight = 240;
    const x = Math.min(e.clientX, window.innerWidth - menuWidth - 8);
    const y = Math.min(e.clientY, window.innerHeight - menuHeight - 8);
    tabContextMenu = {
      open: true,
      x: Math.max(8, x),
      y: Math.max(8, y),
      tab,
    };
  }

  function closeTabContextMenu() {
    tabContextMenu.open = false;
    tabContextMenu.tab = null;
  }

  async function handleContextMenuAction(action: 'close' | 'closeOthers' | 'closeRight' | 'closeAll' | 'copyPath' | 'copyName' | 'reveal') {
    const target = tabContextMenu.tab;
    closeTabContextMenu();
    if (!target) return;

    switch (action) {
      case 'close':
        await handleCloseTab(target.id);
        break;
      case 'closeOthers':
        if (target.path !== currentFilePath && !(await leaveCurrentDoc())) return;
        closeOtherTabs(target.id);
        await loadTabContent(target);
        break;
      case 'closeRight':
        if (!(await leaveCurrentDoc())) return;
        closeTabsToRight(target.id);
        const cur = getActiveTab();
        if (cur) await loadTabContent(cur);
        break;
      case 'closeAll':
        if (!(await leaveCurrentDoc())) return;
        closeAllTabs();
        currentFilePath = null;
        currentDocTitle = 'Untitled Document.md';
        rawMarkdown = '';
        if (editorView) {
          editorView.dispatch({
            changes: { from: 0, to: editorView.state.doc.length, insert: '' },
          });
        }
        renderedHtml = '';
        break;
      case 'copyPath':
        await navigator.clipboard.writeText(target.path);
        showToast(t('editor.pathCopied'), 'success');
        break;
      case 'copyName':
        await navigator.clipboard.writeText(target.title.replace(/^🔒\s*/, ''));
        showToast(t('editor.nameCopied'), 'success');
        break;
      case 'reveal':
        if (!target.isVault) {
          try {
            await invoke('workspace_reveal_file', { filePath: target.path });
          } catch (err) {
            console.warn('Failed to reveal file:', err);
            showToast(t('editor.revealFailed'), 'error');
          }
        }
        break;
    }
  }

  async function handleCloseTab(id: string) {
    if (id === editorTabId() && !(await leaveCurrentDoc())) return;
    closeTab(id);
    const nextActive = getActiveTab();
    if (nextActive) {
      await loadTabContent(nextActive);
    } else {
      currentFilePath = null;
      currentDocTitle = t('editor.untitledDocument');
      rawMarkdown = '';
      if (editorView) {
        editorView.dispatch({
          changes: { from: 0, to: editorView.state.doc.length, insert: '' },
        });
      }
      renderedHtml = '';
      updateDocumentContext({
        active_doc_path: null,
        active_doc_title: t('editor.untitledDocument'),
        active_doc_content: '',
        selected_text: '',
        is_vault_doc: false,
      });
    }
  }

  function handleNewTab() {
    createNewFile();
  }

  async function openFile(node: FileNode) {
    if (node.is_dir) return;
    if (node.path !== currentFilePath && !(await leaveCurrentDoc())) return;
    recentPaths = [node.path, ...recentPaths.filter((p) => p !== node.path)].slice(0, 30);
    try {
      openTab(node.path, node.name, false);
      const target = getActiveTab();
      if (target) {
        await loadTabContent(target);
      }

      // Don't override workspacePath if opened file is already inside current workspacePath
      const lastSlash = node.path.lastIndexOf('/');
      if (lastSlash > 0) {
        const parentDir = node.path.substring(0, lastSlash);
        const isInsideWorkspace =
          workspacePath !== '.' &&
          (node.path === workspacePath ||
            node.path.startsWith(workspacePath.endsWith('/') ? workspacePath : `${workspacePath}/`));
        if (!isInsideWorkspace && parentDir !== workspacePath) {
          loadDirectory(parentDir);
        }
      }
    } catch (e) {
      console.error('Failed to open file:', e);
    }
  }

  // Open a file from the native OS file picker (for arbitrary paths outside the workspace)
  async function openFileFromDialog() {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [
          { name: 'Documents', extensions: ['md', 'markdown', 'txt', 'pdf', 'docx', 'xlsx', 'json', 'yaml', 'yml', 'toml', 'html', 'css', 'js', 'ts'] },
          { name: 'All files', extensions: ['*'] },
        ],
      });
      if (selected) {
        const path = String(selected);
        const parts = path.split('/');
        const name = parts[parts.length - 1] || path;
        await openFile({ name, path, is_dir: false });
      }
    } catch (e) {
      console.warn('Open file dialog failed:', e);
    }
  }

  // Global search across all markdown files in the workspace
  async function runGlobalSearch() {
    const q = searchQuery.trim().toLowerCase();
    if (!q) {
      searchResults = [];
      return;
    }
    isSearching = true;
    try {
      const files = collectNotes(fileTree).filter((n) => !n.is_dir);
      const results: Array<{ path: string; line: number; snippet: string; title: string }> = [];
      const limit = 200;
      for (const file of files) {
        if (results.length >= limit) break;
        try {
          const res = await invoke<any>('workspace_read_file', { filePath: file.path });
          const content = typeof res === 'string' ? res : (res?.content ?? '');
          const lines = content.split('\n');
          for (let i = 0; i < lines.length; i++) {
            if (results.length >= limit) break;
            if (lines[i].toLowerCase().includes(q)) {
              results.push({
                path: file.path,
                line: i + 1,
                snippet: lines[i].trim().slice(0, 160),
                title: file.name,
              });
            }
          }
        } catch {
          /* skip unreadable */
        }
      }
      searchResults = results;
    } finally {
      isSearching = false;
    }
  }

  function scheduleSearch() {
    if (searchDebounce) clearTimeout(searchDebounce);
    searchDebounce = setTimeout(runGlobalSearch, 300);
  }

  async function openSearchResult(r: { path: string; line: number }) {
    const parts = r.path.split('/');
    const name = parts[parts.length - 1] || r.path;
    const node: FileNode = { name, path: r.path, is_dir: false };
    await openFile(node);
    await openPathAtLine(r.path, r.line, '');
    searchResults = [];
  }

  // Knowledge map: for a given center doc, find its outgoing links + incoming backlinks
  function buildKnowledgeLinks(centerPath: string) {
    const centerKey = noteKey(centerPath);
    const centerNote = knowledgeIndex?.notes.get(centerKey);
    const outgoing: string[] = centerNote
      ? [...new Set(centerNote.links.map((l) => l.target))]
      : [];
    const incoming = knowledgeIndex
      ? getBacklinks(knowledgeIndex, centerPath).map((b) => b.sourcePath || b.sourceName)
      : [];
    return { outgoing, incoming };
  }

  async function enterVaultMode() {
    isVaultMode = true;
    try {
      const initialized = await invoke<boolean>('is_vault_initialized');
      isVaultSetup = !initialized;
      if (!isVaultUnlocked) {
        vaultModalOpen = true;
        vaultPassword = '';
        vaultConfirmPassword = '';
        vaultPasswordError = '';
        return;
      }
      await loadVaultDocs();
    } catch (e) {
      console.warn('Vault status check error:', e);
    }
  }

  async function leaveVaultMode() {
    isVaultMode = false;
    // Needs the key. If it fails the text stays in the editor as unsaved, so locking is safe.
    await docSaver.flush();
    if (isVaultMode) return; // the user went back to the vault meanwhile
    isVaultUnlocked = false;
    vaultDocs = [];
    try {
      await invoke('lock_vault');
    } catch (e) {
      console.warn('Failed to lock vault:', e);
    }
  }

  async function handleVaultPasswordSubmit() {
    vaultPasswordError = '';
    const pass = vaultPassword.trim();
    if (pass.length < 8) {
      vaultPasswordError = t('editor.passwordMinLength');
      return;
    }
    if (isVaultSetup) {
      if (pass !== vaultConfirmPassword.trim()) {
        vaultPasswordError = t('editor.passwordMismatch');
        return;
      }
    }

    isVaultModalLoading = true;
    try {
      await invoke('validate_vault_password', { password: pass });
      isVaultUnlocked = true;
      vaultModalOpen = false;
      vaultPassword = '';
      vaultConfirmPassword = '';
      // A vault document edited while the vault was locked can be saved now.
      await docSaver.flush();
      await loadVaultDocs();
      showToast(isVaultSetup ? 'Master password set & vault unlocked' : 'Vault unlocked', 'success');
    } catch (e: any) {
      vaultPasswordError = typeof e === 'string' ? e : (e?.message || 'Master password salah');
    } finally {
      isVaultModalLoading = false;
    }
  }

  function closeVaultModal() {
    vaultModalOpen = false;
    vaultPassword = '';
    vaultConfirmPassword = '';
    vaultPasswordError = '';
    // Latch so the panel-sync effect does not immediately re-open the dialog.
    // The user can still re-trigger it by switching panels away and back.
    vaultModalDismissed = true;
    if (!isVaultUnlocked) {
      isVaultMode = false;
    }
  }

  async function loadVaultDocs() {
    if (!isVaultUnlocked) return;
    try {
      vaultDocs = await invoke<any[]>('vault_list_documents', { callerProfileId: 'default' });
      if (vaultDocs.length > 0 && !currentFilePath?.startsWith('vault://')) {
        openVaultDoc(vaultDocs[0]);
      }
    } catch (e) {
      console.warn('Vault list error:', e);
    }
  }

  async function openVaultDoc(doc: any) {
    if (!isVaultUnlocked) {
      await enterVaultMode();
      return;
    }
    // Also for the document already open: it is reloaded from the list below.
    if (!(await leaveCurrentDoc())) return;
    const freshDoc = vaultDocs.find((d) => String(d.id) === String(doc.id)) || doc;
    const tabId = `vault://${freshDoc.id}`;
    const title = `🔒 ${freshDoc.title}`;
    openTab(tabId, title, true);
    currentFilePath = tabId;
    currentDocTitle = title;
    rawMarkdown = freshDoc.content || '';
    await tick();
    if (editorView) {
      editorView.dispatch({
        changes: { from: 0, to: editorView.state.doc.length, insert: rawMarkdown },
      });
    }
    renderMarkdown(rawMarkdown);
    updateDocumentContext({
      active_doc_path: tabId,
      active_doc_title: title,
      active_doc_content: rawMarkdown,
      selected_text: '',
      is_vault_doc: true,
    });
  }

  function getParentPath(filePath: string): string {
    const parts = filePath.split('/');
    if (parts.length <= 1) return '.';
    parts.pop();
    return parts.join('/') || '/';
  }

  function getDuplicateName(originalName: string, isDir: boolean): string {
    if (isDir) {
      return `${originalName} copy`;
    }
    const lastDot = originalName.lastIndexOf('.');
    if (lastDot > 0) {
      const base = originalName.substring(0, lastDot);
      const ext = originalName.substring(lastDot);
      return `${base} copy${ext}`;
    }
    return `${originalName} copy`;
  }

  function openFileContextMenu(e: MouseEvent, node: FileNode) {
    e.preventDefault();
    e.stopPropagation();
    selectedFileNode = node;
    fileContextMenu = {
      open: true,
      x: Math.min(e.clientX, window.innerWidth - 240),
      y: Math.min(e.clientY, window.innerHeight - 380),
      node,
      isBackground: false,
    };
  }

  function openSidebarBackgroundContextMenu(e: MouseEvent) {
    if ((e.target as HTMLElement)?.closest('button, [role="button"], input')) return;
    e.preventDefault();
    fileContextMenu = {
      open: true,
      x: Math.min(e.clientX, window.innerWidth - 240),
      y: Math.min(e.clientY, window.innerHeight - 240),
      node: null,
      isBackground: true,
    };
  }

  function closeFileContextMenu() {
    fileContextMenu.open = false;
    fileContextMenu.node = null;
  }

  function triggerNewFile(targetDir?: string) {
    closeFileContextMenu();
    if (isVaultMode) {
      if (!isVaultUnlocked) {
        enterVaultMode();
        return;
      }
      fileModal = {
        open: true,
        type: 'file',
        targetDir: 'vault',
        name: `files-${vaultDocs.length + 1}.md`,
        error: null,
      };
      return;
    }

    const dir = targetDir || (selectedFileNode?.is_dir ? selectedFileNode.path : workspacePath);
    fileModal = {
      open: true,
      type: 'file',
      targetDir: dir,
      name: 'new_document.md',
      error: null,
    };
  }

  function triggerNewFolder(targetDir?: string) {
    closeFileContextMenu();
    if (isVaultMode) {
      showToast(t('editor.createDirFilesOnly'), 'info');
      return;
    }

    const dir = targetDir || (selectedFileNode?.is_dir ? selectedFileNode.path : workspacePath);
    fileModal = {
      open: true,
      type: 'folder',
      targetDir: dir,
      name: 'new_folder',
      error: null,
    };
  }

  async function submitCreateFileOrFolder() {
    const cleanName = fileModal.name.trim();
    if (!cleanName) {
      fileModal.error = 'Name cannot be empty';
      return;
    }

    if (fileModal.targetDir === 'vault') {
      let title = cleanName;
      if (!title.endsWith('.md')) {
        title = `${title}.md`;
      }
      try {
        const newDoc: any = await invoke('vault_save_document', {
          input: { title, content: '# ' + title + '\n\n', tags: [] },
          callerProfileId: 'default',
        });
        await loadVaultDocs();
        openVaultDoc(newDoc);
        fileModal.open = false;
        showToast(t('editor.vaultNoteCreated', { title }), 'success');
      } catch (e) {
        fileModal.error = `${t('editor.vaultNoteFailed')}${e}`;
      }
      return;
    }

    const dir = fileModal.targetDir || workspacePath;
    const targetPath = dir === '.' ? cleanName : `${dir}/${cleanName}`;

    if (fileModal.type === 'file') {
      try {
        await invoke('workspace_create_file', { filePath: targetPath });
        await loadDirectory(workspacePath);
        if (dir !== '.' && dir !== workspacePath) {
          const next = new Set(expandedDirs);
          next.add(dir);
          expandedDirs = next;
        }
        openFile({ name: cleanName, path: targetPath, is_dir: false });
        fileModal.open = false;
        showToast(t('editor.fileCreated', { name: cleanName }), 'success');
      } catch (e) {
        fileModal.error = `${t('editor.fileFailed')}${e}`;
      }
    } else {
      try {
        await invoke('workspace_create_directory', { dirPath: targetPath });
        await loadDirectory(workspacePath);
        const next = new Set(expandedDirs);
        next.add(targetPath);
        if (dir !== '.' && dir !== workspacePath) {
          next.add(dir);
        }
        expandedDirs = next;
        fileModal.open = false;
        showToast(t('editor.folderCreated', { name: cleanName }), 'success');
      } catch (e) {
        fileModal.error = `${t('editor.folderFailed')}${e}`;
      }
    }
  }

  async function createNewFile() {
    triggerNewFile();
  }

  async function createNewDirectory() {
    triggerNewFolder();
  }

  function triggerRename(node?: FileNode | null) {
    closeFileContextMenu();
    const target = node || selectedFileNode;
    if (!target) return;
    renameModal = {
      open: true,
      node: target,
      name: target.name,
      error: null,
    };
  }

  async function submitRename() {
    if (!renameModal.node) return;
    const target = renameModal.node;
    const cleanName = renameModal.name.trim();
    if (!cleanName) {
      renameModal.error = 'Name cannot be empty';
      return;
    }
    if (cleanName === target.name) {
      renameModal.open = false;
      return;
    }

    const parentDir = getParentPath(target.path);
    const newPath = parentDir === '.' ? cleanName : `${parentDir}/${cleanName}`;

    try {
      if (isEditorDocInside(target.path)) await docSaver.flush();
      await invoke('workspace_rename_file', { oldPath: target.path, newPath });
      if (!target.is_dir) {
        const cached = noteContentCache.get(target.path);
        if (cached) {
          noteContentCache.delete(target.path);
          noteContentCache.set(newPath, cached);
        }
        await updateLinksAfterRename(target.name, cleanName);
        // I-02: carry the note's asset folder across a folder-changing rename so
        // relative image links keep resolving.
        try {
          await invoke('workspace_move_note_assets', {
            oldDocPath: target.path,
            newDocPath: newPath,
            assetFolder: assetFolderName,
          });
        } catch (e) {
          console.warn('Failed to move note assets on rename:', e);
        }
      }

      // Sync tabs
      if (!target.is_dir) {
        for (const tab of tabs) {
          if (tab.path === target.path) {
            tab.path = newPath;
            tab.title = cleanName;
            if (tab.id === activeTabId) {
              currentFilePath = newPath;
              currentDocTitle = cleanName;
              updateDocumentContext({
                active_doc_path: newPath,
                active_doc_title: cleanName,
              });
            }
          }
        }
      } else {
        const prefix = target.path.endsWith('/') ? target.path : target.path + '/';
        const newPrefix = newPath.endsWith('/') ? newPath : newPath + '/';
        for (const tab of tabs) {
          if (tab.path === target.path || tab.path.startsWith(prefix)) {
            tab.path = newPrefix + tab.path.slice(prefix.length);
            tab.title = tab.path.split('/').pop() || tab.title;
            if (tab.id === activeTabId) {
              currentFilePath = tab.path;
              currentDocTitle = tab.title;
              updateDocumentContext({
                active_doc_path: tab.path,
                active_doc_title: tab.title,
              });
            }
          }
        }
      }

      if (selectedFileNode?.path === target.path) {
        selectedFileNode = { ...target, name: cleanName, path: newPath };
      }

      await loadDirectory(workspacePath);
      renameModal.open = false;
      showToast(`Renamed to "${cleanName}"`, 'success');
    } catch (e) {
      renameModal.error = `Rename failed: ${e}`;
    }
  }

  function triggerDelete(node?: FileNode | null) {
    closeFileContextMenu();
    const target = node || selectedFileNode;
    if (!target) return;
    deleteModal = {
      open: true,
      node: target,
      loading: false,
    };
  }

  async function submitDelete() {
    if (!deleteModal.node) return;
    const target = deleteModal.node;
    deleteModal.loading = true;

    try {
      if (isEditorDocInside(target.path)) await docSaver.flush();
      await invoke('workspace_delete_file', { filePath: target.path });
      // The file is gone on purpose; closing its tab must not try to save it.
      if (isEditorDocInside(target.path)) docSaver.discard();

      if (!target.is_dir) {
        const tabToClose = tabs.find((t) => t.path === target.path);
        if (tabToClose) {
          await handleCloseTab(tabToClose.id);
        }
      } else {
        const prefix = target.path.endsWith('/') ? target.path : target.path + '/';
        const tabsToClose = tabs.filter(
          (t) => t.path === target.path || t.path.startsWith(prefix)
        );
        for (const tab of tabsToClose) {
          await handleCloseTab(tab.id);
        }
      }

      if (selectedFileNode?.path === target.path) {
        selectedFileNode = null;
      }

      await loadDirectory(workspacePath);
      deleteModal.open = false;
      showToast(`Deleted "${target.name}"`, 'success');
    } catch (e) {
      showToast(`Failed to delete: ${e}`, 'error');
    } finally {
      deleteModal.loading = false;
    }
  }

  async function handleDuplicate(node?: FileNode | null) {
    closeFileContextMenu();
    const target = node || selectedFileNode;
    if (!target) return;

    const parentDir = getParentPath(target.path);
    const dupName = getDuplicateName(target.name, target.is_dir);
    const destPath = parentDir === '.' ? dupName : `${parentDir}/${dupName}`;

    try {
      await invoke('workspace_copy_file', {
        srcPath: target.path,
        destPath,
      });
      await loadDirectory(workspacePath);
      showToast(`Duplicated "${dupName}"`, 'success');
    } catch (e) {
      showToast(`Failed to duplicate: ${e}`, 'error');
    }
  }

  function handleCut(node?: FileNode | null) {
    closeFileContextMenu();
    const target = node || selectedFileNode;
    if (!target) return;
    fileClipboard = { mode: 'cut', node: target };
    showToast(`Cut "${target.name}" to clipboard`, 'info');
  }

  function handleCopy(node?: FileNode | null) {
    closeFileContextMenu();
    const target = node || selectedFileNode;
    if (!target) return;
    fileClipboard = { mode: 'copy', node: target };
    showToast(`Copied "${target.name}" to clipboard`, 'info');
  }

  async function handlePaste(destDir?: string) {
    closeFileContextMenu();
    if (!fileClipboard) return;
    const src = fileClipboard.node;
    const targetDir = destDir || (selectedFileNode?.is_dir ? selectedFileNode.path : workspacePath);

    if (src.is_dir) {
      const srcPrefix = src.path.endsWith('/') ? src.path : src.path + '/';
      if (targetDir === src.path || targetDir.startsWith(srcPrefix)) {
        showToast('Cannot copy or move a folder into itself', 'error');
        return;
      }
    }

    const srcParent = getParentPath(src.path);
    let destName = src.name;
    if (fileClipboard.mode === 'copy' && targetDir === srcParent) {
      destName = getDuplicateName(src.name, src.is_dir);
    }

    const targetPath = targetDir === '.' ? destName : `${targetDir}/${destName}`;

    try {
      if (fileClipboard.mode === 'copy') {
        await invoke('workspace_copy_file', {
          srcPath: src.path,
          destPath: targetPath,
        });
        showToast(`Pasted copy "${destName}"`, 'success');
      } else {
        if (isEditorDocInside(src.path)) await docSaver.flush();
        await invoke('workspace_rename_file', {
          oldPath: src.path,
          newPath: targetPath,
        });

        if (!src.is_dir) {
          for (const tab of tabs) {
            if (tab.path === src.path) {
              tab.path = targetPath;
              tab.title = destName;
              if (tab.id === activeTabId) {
                currentFilePath = targetPath;
                currentDocTitle = destName;
                updateDocumentContext({
                  active_doc_path: targetPath,
                  active_doc_title: destName,
                });
              }
            }
          }
        } else {
          const prefix = src.path.endsWith('/') ? src.path : src.path + '/';
          const newPrefix = targetPath.endsWith('/') ? targetPath : targetPath + '/';
          for (const tab of tabs) {
            if (tab.path === src.path || tab.path.startsWith(prefix)) {
              tab.path = newPrefix + tab.path.slice(prefix.length);
              tab.title = tab.path.split('/').pop() || tab.title;
              if (tab.id === activeTabId) {
                currentFilePath = tab.path;
                currentDocTitle = tab.title;
                updateDocumentContext({
                  active_doc_path: tab.path,
                  active_doc_title: tab.title,
                });
              }
            }
          }
        }

        fileClipboard = null;
        showToast(`Moved "${destName}"`, 'success');
      }

      await loadDirectory(workspacePath);
    } catch (e) {
      showToast(`Paste failed: ${e}`, 'error');
    }
  }

  async function handleSendToVault(node: FileNode) {
    closeFileContextMenu();
    if (node.is_dir) {
      showToast('Only markdown documents can be sent to Vault', 'info');
      return;
    }

    let content = '';
    if (currentFilePath === node.path) {
      content = rawMarkdown;
    } else {
      try {
        const res = await invoke<any>('workspace_read_file', { filePath: node.path });
        content = typeof res === 'string' ? res : (res?.content ?? '');
      } catch (e) {
        showToast(`Failed to read file: ${e}`, 'error');
        return;
      }
    }

    try {
      await invoke('vault_save_document', {
        input: {
          title: node.name,
          content: content || '# ' + node.name + '\n\n',
          tags: ['workspace-export'],
        },
        callerProfileId: 'default',
      });
      if (isVaultUnlocked) {
        await loadVaultDocs();
      }
      showToast(`Encrypted & saved "${node.name}" to Vault`, 'success');
    } catch (e) {
      showToast(`Failed to save to vault: ${e}`, 'error');
    }
  }

  async function handleSendToHanaAi(node: FileNode) {
    closeFileContextMenu();
    if (node.is_dir) {
      showToast('Please select a file to send to Hana AI', 'info');
      return;
    }

    let content = '';
    if (currentFilePath === node.path) {
      content = rawMarkdown;
    } else {
      try {
        const res = await invoke<any>('workspace_read_file', { filePath: node.path });
        content = typeof res === 'string' ? res : (res?.content ?? '');
      } catch (e) {
        showToast(`Failed to read file: ${e}`, 'error');
        return;
      }
    }

    updateDocumentContext({
      active_doc_path: node.path,
      active_doc_title: node.name,
      active_doc_content: content,
      selected_text: '',
      is_vault_doc: false,
    });

    openAiChat();
    showToast(`"${node.name}" context attached to Hana AI`, 'success');
  }

  async function handleCopyFullPath(node: FileNode) {
    closeFileContextMenu();
    try {
      await navigator.clipboard.writeText(node.path);
      showToast(t('editor.pathCopied'), 'success');
    } catch {
      showToast('Failed to copy full path', 'error');
    }
  }

  async function handleCopyRelativePath(node: FileNode) {
    closeFileContextMenu();
    try {
      let rel = node.path;
      if (workspacePath !== '.' && rel.startsWith(workspacePath)) {
        rel = rel.slice(workspacePath.length).replace(/^\/+/, '');
      }
      await navigator.clipboard.writeText(rel);
      showToast(t('editor.copyRelativePath') + ' copied!', 'success');
    } catch {
      showToast('Failed to copy relative path', 'error');
    }
  }

  async function handleRevealFile(filePath: string) {
    closeFileContextMenu();
    try {
      await invoke('workspace_reveal_file', { filePath });
    } catch (err) {
      console.warn('Failed to reveal file:', err);
      showToast(t('editor.revealFailed'), 'error');
    }
  }

  async function handleOpenFileNativeApp(filePath: string) {
    closeFileContextMenu();
    try {
      await invoke('workspace_open_file_app', { filePath });
      showToast(t('editor.openedInNativeApp', { name: filePath.split('/').pop() ?? 'file' }), 'success');
    } catch (err) {
      console.warn('Failed to open file in native app:', err);
      showToast(t('editor.openNativeAppFailed', { error: String(err) }), 'error');
    }
  }

  async function handleRefreshWorkspace() {
    closeFileContextMenu();
    if (isVaultMode) {
      if (isVaultUnlocked) {
        await loadVaultDocs();
      }
    } else {
      await loadDirectory(workspacePath);
    }
    showToast(t('editor.refresh') + ' OK', 'success');
  }

  function handleSelectNode(node: FileNode) {
    selectedFileNode = node;
  }

  function handleQuickNewFile(node: FileNode) {
    triggerNewFile(node.path);
  }

  function handleQuickNewFolder(node: FileNode) {
    triggerNewFolder(node.path);
  }

  async function exportHtml() {
    // CAMark HTML export is free tier (09 §8.1)
    /* free tier allowed on all editions */
    /* no-op pro check for html export */
    /* unrestricted html generation */
    const defaultName = currentDocTitle.replace(/\.md$/, '.html').replace('🔒 ', '');
    const targetPath = prompt(t('editor.saveHtmlAs'), `/tmp/${defaultName}`);
    if (!targetPath) return;

    try {
      const res = await invoke<any>('export_document_html', {
        htmlContent: renderedHtml,
        docTitle: currentDocTitle,
        targetPath,
      });
      showToast(res.message || t('editor.exportHtmlSuccess'), 'success');
    } catch (e) {
      alert(`${t('editor.exportHtmlFailed')}${e}`);
    }
  }

  async function exportPdf() {
    if (!(await invoke('verify_pro_feature', { feature: 'pdf_export' }).then(() => true).catch(() => false))) {
      showToast(t('pro.exportExclusive'), 'error');
      return;
    }
    // Native print dialog (WebView Print -> Save as PDF)
    window.print();
  }

  async function handlePreviewClick(e: MouseEvent) {
    const target = e.target as HTMLElement;
    if (!target) return;

    // Handle Code Block Copy Button
    const copyBtn = target.closest('.code-copy-btn') as HTMLButtonElement | null;
    if (copyBtn) {
      const encoded = copyBtn.getAttribute('data-code');
      if (encoded) {
        const codeText = decodeURIComponent(encoded);
        await navigator.clipboard.writeText(codeText);
        copyBtn.classList.add('copied');
        copyBtn.innerHTML = `
          <svg class="w-3 h-3 text-emerald-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7"/></svg>
          ${t('common.copied')}
        `;
        setTimeout(() => {
          copyBtn.classList.remove('copied');
          copyBtn.innerHTML = `
            <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z"/></svg>
            ${t('common.copy')}
          `;
        }, 2000);
      }
      return;
    }

    // Interactive GFM Task List Checkboxes
    if (target.tagName === 'INPUT' && target.getAttribute('type') === 'checkbox') {
      const checkbox = target as HTMLInputElement;
      const all = Array.from(
        (previewElement ?? document).querySelectorAll('input[type="checkbox"]')
      );
      const idx = all.indexOf(checkbox);
      const updated = idx >= 0 ? toggleNthTask(rawMarkdown, idx, checkbox.checked) : null;
      if (updated !== null) {
        rawMarkdown = updated;
        if (editorView) {
          editorView.dispatch({
            changes: { from: 0, to: editorView.state.doc.length, insert: updated },
          });
        }
        renderMarkdown(updated);
        docSaver.schedule();
      }
      return;
    }

    // Markdown Links & Anchors (TOC internal headings, relative .md, external web)
    if (target.tagName === 'IMG' && !target.closest('a')) {
      lightboxSrc = (target as HTMLImageElement).src;
      return;
    }

    const wiki = target.closest('a.wikilink') as HTMLAnchorElement | null;
    if (wiki) {
      e.preventDefault();
      const rawName = wiki.getAttribute('data-wikilink') ?? '';
      const heading = wiki.getAttribute('data-heading') ?? '';
      const ref = parseCodeFileRef(rawName);
      const name = ref.path;
      const line = Number(wiki.getAttribute('data-line') ?? '') || ref.line;
      // If data-wikilink is an absolute/relative file path (auto-link case),
      // resolve it directly; otherwise fall back to basename search.
      const looksLikePath = name.includes('/') || name.endsWith('.md') || name.endsWith('.pdf') || name.endsWith('.docx');
      if (looksLikePath) {
        const resolved = resolveWorkspaceFile(name);
        if (resolved) await openPathAtLine(resolved, line, heading);
        else showToast(`${t('editor.noteNotFound', { name })}`, 'error');
      } else {
        const note = findNoteByName(name);
        if (note) await openPathAtLine(note.path, line, heading);
        else showToast(`${t('editor.noteNotFound', { name })}`, 'error');
      }
      return;
    }

    const anchor = target.closest('a') as HTMLAnchorElement | null;
    if (anchor) {
      const href = anchor.getAttribute('href');
      if (href) {
        e.preventDefault();
        e.stopPropagation();

        if (href.startsWith('#')) {
          const targetId = decodeURIComponent(href.slice(1));
          if (previewElement) {
            let el = previewElement.querySelector(`#${CSS.escape(targetId)}`);
            if (!el) {
              const normalized = targetId.toLowerCase().replace(/[^\w\s-]/g, '').trim().replace(/\s+/g, '-');
              el = previewElement.querySelector(`#${CSS.escape(normalized)}`);
              if (!el) {
                const headings = Array.from(previewElement.querySelectorAll('h1, h2, h3, h4, h5, h6'));
                el = headings.find((h) => {
                  const hText = (h.textContent || '').toLowerCase().replace(/[^\w\s-]/g, '').trim().replace(/\s+/g, '-');
                  return hText === normalized || hText.includes(normalized) || normalized.includes(hText);
                }) || null;
              }
            }
            if (el) {
              el.scrollIntoView({ behavior: 'smooth', block: 'start' });
            }
          }
        } else if (href.startsWith('http://') || href.startsWith('https://') || href.startsWith('mailto:')) {
          try {
            await invoke('workspace_reveal_file', { filePath: href });
          } catch {
            window.open(href, '_blank');
          }
        } else if (href.endsWith('.md') || href.includes('.md#') || !href.includes('://')) {
          let targetPath = decodeURIComponent(href.split('#')[0]);
          const hash = href.split('#')[1] ?? '';
          const line = /^L?\d+$/i.test(hash) ? Number(hash.replace(/^L/i, '')) : 0;
          if (currentFilePath && !currentFilePath.startsWith('vault://')) {
            // Resolve relative links against the file's own directory, NOT workspacePath.
            // currentFilePath can be relative (e.g. "docs/00-README.md") or absolute.
            const currentDir = currentFilePath.includes('/')
              ? currentFilePath.substring(0, currentFilePath.lastIndexOf('/'))
              : '.';
            if (targetPath.startsWith('./')) {
              targetPath = `${currentDir}/${targetPath.slice(2)}`;
            } else if (!targetPath.startsWith('/')) {
              // Normalize leading "../" if the file is at root
              if (currentDir === '.') {
                targetPath = targetPath;
              } else {
                targetPath = `${currentDir}/${targetPath}`;
              }
            }
            // Normalize the path (remove ".." segments, deduplicate slashes)
            const parts = targetPath.split('/');
            const normalized: string[] = [];
            for (const part of parts) {
              if (part === '..') {
                normalized.pop();
              } else if (part !== '.' && part !== '') {
                normalized.push(part);
              }
            }
            targetPath = normalized.join('/');
          }
          const resolved = resolveWorkspaceFile(targetPath) ?? targetPath;
          const parts = resolved.split('/');
          const name = parts[parts.length - 1] || 'document.md';
          if (resolved.toLowerCase().endsWith('.md') || resolved.toLowerCase().endsWith('.markdown')) {
            await openPathAtLine(resolved, line, '');
          } else {
            openFile({ name, path: resolved, is_dir: false });
          }
        }
      }
      return;
    }
  }
</script>

<div class="h-full flex flex-col bg-white dark:bg-[#161616] text-neutral-800 dark:text-neutral-200 overflow-hidden font-sans relative">
  <!-- Unified Studio Header & Tab Bar (h-10 / 40px) -->
  <header class="h-10 border-b border-neutral-200 dark:border-neutral-800 bg-neutral-100/90 dark:bg-[#121212] px-2 flex items-center justify-between gap-2 z-10 shrink-0 no-print select-none">
    <!-- Left: File Tree Toggle & Saving State -->
    <div class="flex items-center gap-1.5 shrink-0">
      <button
        onclick={toggleFileTree}
        class="p-1.5 rounded-lg transition-colors {showFileTree ? 'bg-cyan-500/10 text-cyan-600 dark:text-cyan-400 border border-cyan-500/20' : 'text-neutral-500 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-white hover:bg-neutral-200/70 dark:hover:bg-neutral-800'}"
        title={t('editor.toggleFilePanel')}
        aria-label={t('a11y.toggleExplorerRail')}
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z" />
        </svg>
      </button>

      <div class="h-4 w-px bg-neutral-300 dark:bg-neutral-800 mx-0.5"></div>
    </div>

    <!-- Scroll Left Button (hidden when few tabs: nothing to scroll) -->
    {#if !tabsFew}
    <button
      type="button"
      onclick={scrollTabsLeft}
      class="h-7 w-5 rounded flex items-center justify-center text-neutral-400 hover:text-neutral-700 dark:hover:text-white hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60 transition-colors shrink-0 select-none cursor-pointer"
      title={t('a11y.scrollTabsLeft')}
      aria-label={t('a11y.scrollTabsLeft')}
    >
      <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
      </svg>
    </button>
    {/if}

    <!-- Center/Fill: Document Tabs Strip -->
    <div
      bind:this={tabsContainerEl}
      onwheel={handleTabsWheel}
      class="flex-1 min-w-0 flex items-center gap-1 overflow-x-auto scrollbar-none h-full pt-1 scroll-smooth"
    >
      {#each tabs as tab (tab.id)}
        {@const isActive = tab.id === activeTabId}
        <div
          role="button"
          tabindex="0"
          data-tab-id={tab.id}
          draggable="true"
          ondragstart={(e) => handleTabDragStart(e, tab.id)}
          ondragover={(e) => handleTabDragOver(e, tab.id)}
          ondrop={(e) => handleTabDrop(e, tab.id)}
          ondragend={handleTabDragEnd}
          onclick={() => handleSelectTab(tab.id)}
          oncontextmenu={(e) => handleTabContextMenu(e, tab)}
          onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') handleSelectTab(tab.id); }}
          class="group relative h-8 px-2.5 rounded-t-md flex items-center gap-1.5 text-xs font-mono transition-all cursor-pointer border-t border-x flex-shrink min-w-[70px] max-w-[140px] sm:max-w-[190px] {isActive ? 'bg-white dark:bg-[#1a1a1a] text-cyan-600 dark:text-cyan-400 border-neutral-300 dark:border-neutral-700/80 shadow-2xs font-semibold' : 'bg-transparent border-transparent text-neutral-500 hover:text-neutral-800 dark:text-neutral-400 dark:hover:text-neutral-200 hover:bg-neutral-200/50 dark:hover:bg-neutral-800/40'} {draggingTabId === tab.id ? 'opacity-40' : ''} {tabDropTarget?.id === tab.id && draggingTabId !== tab.id ? (tabDropTarget.after ? 'shadow-[inset_-2px_0_0_0_#06b6d4]' : 'shadow-[inset_2px_0_0_0_#06b6d4]') : ''}"
          title={tab.path}
        >
          {#if isActive}
            <span class="absolute top-0 left-0 right-0 h-[2px] bg-cyan-500 rounded-t" aria-hidden="true"></span>
          {/if}

          <span class="shrink-0 text-[11px] flex items-center justify-center">
            {#if tab.isVault}
              🔒
            {:else if tab.path.endsWith('.rs')}
              <span class="text-orange-500 font-bold text-[9px] font-mono">RS</span>
            {:else if tab.path.endsWith('.py') || tab.path.endsWith('.pyw')}
              <span class="text-yellow-500 font-bold text-[9px] font-mono">PY</span>
            {:else if tab.path.endsWith('.js') || tab.path.endsWith('.ts') || tab.path.endsWith('.jsx') || tab.path.endsWith('.tsx')}
              <span class="text-cyan-400 font-bold text-[9px] font-mono">JS</span>
            {:else if tab.path.endsWith('.json')}
              <span class="text-amber-400 font-bold text-[9px] font-mono">{`{}`}</span>
            {:else if tab.path.endsWith('.toml') || tab.path.endsWith('.yaml') || tab.path.endsWith('.yml')}
              <span class="text-purple-400 font-bold text-[9px] font-mono">⚙</span>
            {:else if tab.path.endsWith('.html') || tab.path.endsWith('.css') || tab.path.endsWith('.svelte')}
              <span class="text-rose-400 font-bold text-[9px] font-mono">&lt;&gt;</span>
            {:else}
              <svg class="w-3.5 h-3.5 opacity-70" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 12h6m-6 4h6m2 5H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" />
              </svg>
            {/if}
          </span>

          <span class="truncate flex-1 min-w-0">{tab.title}</span>
          {#if tab.changedOnDisk}
            <span
              class="w-2 h-2 rounded-full bg-amber-500 shrink-0"
              title={t('editor.fileChangedOnDiskTooltip')}
              aria-label={t('editor.changedOnDisk')}
            ></span>
          {:else if tab.isDirty}
            <span
              class="w-1.5 h-1.5 rounded-full bg-cyan-500/70 shrink-0"
              title={t('editor.unsavedChanges')}
              aria-label={t('editor.unsavedChanges')}
            ></span>
          {/if}

          {#if tabs.length > 1}
            <button
              type="button"
              onclick={(e) => {
                e.stopPropagation();
                handleCloseTab(tab.id);
              }}
              class="opacity-60 group-hover:opacity-100 p-0.5 rounded-sm hover:bg-neutral-200 dark:hover:bg-neutral-700 text-neutral-400 hover:text-rose-500 dark:hover:text-rose-400 transition-all shrink-0"
              title={t('editor.closeTabShortcut')}
              aria-label={t('editor.closeTab')}
            >
              <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
              </svg>
            </button>
          {/if}
        </div>
      {/each}
    </div>

    <!-- Scroll Right Button & New Tab Button -->
    <div class="flex items-center gap-0.5 shrink-0">
      {#if !tabsFew}
      <button
        type="button"
        onclick={scrollTabsRight}
        class="h-7 w-5 rounded flex items-center justify-center text-neutral-400 hover:text-neutral-700 dark:hover:text-white hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60 transition-colors select-none cursor-pointer"
        title={t('a11y.scrollTabsRight')}
        aria-label={t('a11y.scrollTabsRight')}
      >
        <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
        </svg>
      </button>
      {/if}

      <button
        type="button"
        onclick={handleNewTab}
        class="h-7 w-7 rounded-md flex items-center justify-center text-neutral-400 hover:text-neutral-700 dark:hover:text-white hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60 transition-colors shrink-0 cursor-pointer"
        title={t('editor.openNewDocShortcut')}
        aria-label={t('editor.newDocument')}
      >
        <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" />
        </svg>
      </button>
    </div>
  </header>

  <!-- Main Multi-Pane Body -->
  <div class="flex-1 flex overflow-hidden min-h-0 relative">
    <!-- Workspace Files / Vault Explorer Sidebar -->
    <aside
      oncontextmenu={(e) => e.preventDefault()}
      class="{showFileTree ? 'w-60 sm:w-64' : 'hidden'} border-r border-neutral-200 dark:border-neutral-800 bg-neutral-50 dark:bg-[#111111] flex flex-col shrink-0 select-none file-tree-sidebar no-print overflow-hidden"
    >
      <!-- Panel header: active panel title + Open File button (driven by icon rail, not sub-tabs) -->
      <div class="px-3 py-2 border-b border-neutral-200 dark:border-neutral-800/80 flex items-center justify-between bg-neutral-100/80 dark:bg-neutral-950/60">
        <span class="text-[10px] font-semibold uppercase tracking-wider text-neutral-500 dark:text-neutral-400">
          {panelIsVault ? t('nav.vault') : panelIsSearch ? t('nav.search') : panelIsBookmarks ? t('nav.bookmarks') : panelIsKnowledge ? t('nav.knowledge') : t('nav.editor')}
        </span>
        <div class="flex items-center gap-1">
          {#if panelIsFiles}
            <!-- Open File from arbitrary path (native OS picker) -->
            <button
              type="button"
              onclick={openFileFromDialog}
              class="p-1 rounded-md hover:bg-neutral-200 dark:hover:bg-neutral-800 text-neutral-500 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-white transition-colors"
              title={t('editor.openFile')}
              aria-label={t('editor.openFile')}
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 16v2a2 2 0 002 2h12a2 2 0 002-2v-2M4 8V6a2 2 0 012-2h3l2 2h4a2 2 0 012 2v2M4 12h16" />
              </svg>
            </button>
          {/if}
        </div>
      </div>

      <!-- Action Sub-header: Title & Top Action Toolbar (New File, New Folder, Refresh) -->
      <div class="p-2.5 px-3 border-b border-neutral-200 dark:border-neutral-800/80 flex items-center justify-between">
        <span class="text-[10px] font-semibold uppercase tracking-wider text-neutral-500 dark:text-neutral-400">
          {isVaultMode ? t('editor.vaultNotes') : t('editor.filesAndFolders')}
        </span>
        <div class="flex items-center gap-1">
          <!-- Sort Menu Button -->
          <div class="relative">
            <button
              type="button"
              onclick={() => (showSortMenu = !showSortMenu)}
              class="p-1 rounded-md hover:bg-neutral-200 dark:hover:bg-neutral-800 text-neutral-500 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-white transition-colors"
              title={t('a11y.sortEntries')}
              aria-label={t('a11y.sortEntries')}
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 4h13M3 8h9m-9 4h6m4 4h4m0 4h2m-9-9l3 3 3-3" />
              </svg>
            </button>
            {#if showSortMenu}
              <div
                class="absolute right-0 top-6 z-50 bg-white dark:bg-[#1a1a1f] border border-neutral-200 dark:border-neutral-700 rounded-lg shadow-xl py-1 min-w-[180px] text-[11px] font-mono"
                role="menu"
              >
                {#each Object.entries(sortModeLabels) as [m, label] (m)}
                  <button
                    type="button"
                    role="menuitem"
                    onclick={() => setTreeSortMode(m as TreeSortMode)}
                    class="w-full text-left px-3 py-1.5 hover:bg-cyan-500/10 hover:text-cyan-600 dark:hover:text-cyan-400 transition-colors {treeSortMode === m ? 'text-cyan-600 dark:text-cyan-400 font-semibold' : 'text-neutral-600 dark:text-neutral-300'}"
                  >
                    {treeSortMode === m ? '✓ ' : ''}{label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
          <!-- Refresh Button -->
          <button
            type="button"
            onclick={handleRefreshWorkspace}
            class="p-1 rounded-md hover:bg-neutral-200 dark:hover:bg-neutral-800 text-neutral-500 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-white transition-colors"
            title={t('editor.refresh')}
            aria-label={t('editor.refresh')}
          >
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
            </svg>
          </button>

          {#if !isVaultMode}
            <!-- New Folder Button (+ Folder) -->
            <button
              type="button"
              onclick={() => triggerNewFolder()}
              class="p-1 rounded-md hover:bg-neutral-200 dark:hover:bg-neutral-800 text-amber-600 dark:text-amber-400 transition-colors"
              title="{t('editor.newFolder')} (+ Folder)"
              aria-label={t('editor.newFolder')}
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 13h6m-3-3v6m-9 1V7a2 2 0 012-2h4l2 2h6a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" />
              </svg>
            </button>
          {/if}

          <!-- New File Button (+ File) -->
          <button
            type="button"
            onclick={() => triggerNewFile()}
            class="p-1 rounded-md hover:bg-neutral-200 dark:hover:bg-neutral-800 {isVaultMode ? 'text-amber-600 dark:text-amber-400' : 'text-cyan-600 dark:text-cyan-400'} transition-colors"
            title="{isVaultMode ? t('editor.createNewVaultNoteTitle') : t('editor.createNewFileTitle')} (+ File)"
            aria-label={t('editor.newFile')}
          >
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" />
            </svg>
          </button>
        </div>
      </div>

      {#if !isVaultMode}
        <!-- Multi-Folder Workspace Header (Zed / VS Code style) -->
        <div class="px-2.5 py-1.5 border-b border-neutral-200 dark:border-neutral-800/80 bg-neutral-100/70 dark:bg-neutral-900/60 flex items-center justify-between gap-1 text-[11px] font-mono relative">
          <div class="flex items-center gap-1.5 min-w-0 flex-1">
            <!-- Workspace Switcher Dropdown Trigger -->
            <button
              type="button"
              onclick={() => (showBookmarksDropdown = !showBookmarksDropdown)}
              class="truncate text-neutral-800 dark:text-neutral-200 font-semibold hover:text-cyan-600 dark:hover:text-cyan-400 flex items-center gap-1 max-w-[130px] sm:max-w-[150px] transition-colors"
              title={t('ui.page.manageWorkspace')}
            >
              <span class="text-xs">⚡</span>
              <span class="truncate">{activeWorkspace ? activeWorkspace.name : (workspacePath === '.' ? './ (Default)' : workspacePath.split('/').filter(Boolean).pop() || '/')}</span>
              <svg class="w-2.5 h-2.5 shrink-0 opacity-60" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
              </svg>
            </button>
          </div>

          <div class="flex items-center gap-1 shrink-0">
            <!-- Add Folder to Workspace (+) -->
            <button
              type="button"
              onclick={addFolderToCurrentWorkspace}
              class="p-1 rounded text-neutral-500 hover:text-cyan-600 dark:text-neutral-400 dark:hover:text-cyan-400 hover:bg-neutral-200 dark:hover:bg-neutral-800 transition-colors"
              title="{t('editor.addFolderToWorkspace')}"
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" />
              </svg>
            </button>

            <!-- Save Workspace Icon -->
            <button
              type="button"
              onclick={() => {
                workspaceModalName = activeWorkspace?.name || 'My Project Workspace';
                showSaveWorkspaceModal = true;
              }}
              class="p-1 rounded text-neutral-500 hover:text-amber-500 dark:text-neutral-400 dark:hover:text-amber-400 hover:bg-neutral-200 dark:hover:bg-neutral-800 transition-colors"
              title="{t('editor.saveWorkspace')}"
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 7H5a2 2 0 00-2 2v9a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-3m-1 4l-3 3m0 0l-3-3m3 3V4" />
              </svg>
            </button>

            <!-- Workspace Manager / Cog -->
            <button
              type="button"
              onclick={() => (showWorkspaceManagerModal = true)}
              class="p-1 rounded text-neutral-500 hover:text-neutral-800 dark:text-neutral-400 dark:hover:text-white hover:bg-neutral-200 dark:hover:bg-neutral-800 transition-colors"
              title="{t('editor.manageWorkspaces')}"
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543-.94-3.31.826-2.37 2.37a1.724 1.724 0 00-1.065 2.572c-1.756.426-1.756 2.924 0 3.35a1.724 1.724 0 002.572 1.065z" />
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 12a3 3 0 11-6 0 3 3 0 016 0z" />
              </svg>
            </button>
          </div>
        </div>

        <!-- Folder Navigation Bar: back / up / breadcrumb -->
        {#if !isVaultMode && canGoBack || canGoUp || folderBreadcrumb.length > 0}
          <div class="px-2 py-1.5 border-b border-neutral-200 dark:border-neutral-800/80 bg-neutral-50 dark:bg-neutral-950/40 flex items-center gap-1 text-[10px] font-mono no-print shrink-0">
            <!-- Back button -->
            <button
              type="button"
              onclick={navigateBack}
              disabled={!canGoBack}
              class="p-1 rounded hover:bg-neutral-200 dark:hover:bg-neutral-800 disabled:opacity-30 disabled:cursor-not-allowed text-neutral-600 dark:text-neutral-300 transition-colors"
              title={t('ui.page.backFolder')}
              aria-label={t('a11y.back')}
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
              </svg>
            </button>
            <!-- Up button -->
            <button
              type="button"
              onclick={goUpFolder}
              disabled={!canGoUp}
              class="p-1 rounded hover:bg-neutral-200 dark:hover:bg-neutral-800 disabled:opacity-30 disabled:cursor-not-allowed text-neutral-600 dark:text-neutral-300 transition-colors"
              title={t('a11y.upOneFolder')}
              aria-label={t('a11y.up')}
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 10l7-7m0 0l7 7m-7-7v18" />
              </svg>
            </button>
            <!-- Breadcrumb -->
            <div class="flex items-center gap-0.5 min-w-0 flex-1 overflow-x-auto scrollbar-none text-neutral-600 dark:text-neutral-300" title={t('ui.page.breadcrumbHint')}>
              <button
                type="button"
                onclick={() => loadDirectory('.', true)}
                class="px-1 rounded hover:bg-cyan-500/10 hover:text-cyan-600 dark:hover:text-cyan-400 transition-colors shrink-0"
              >
                🏠
              </button>
              {#each folderBreadcrumb as seg, i (seg)}
                <span class="text-neutral-400 dark:text-neutral-500 shrink-0">/</span>
                <button
                  type="button"
                  onclick={() => loadDirectory(folderBreadcrumb.slice(0, i + 1).join('/'), true)}
                  class="px-1 rounded hover:bg-cyan-500/10 hover:text-cyan-600 dark:hover:text-cyan-400 transition-colors truncate max-w-[80px] {i === folderBreadcrumb.length - 1 ? 'font-semibold text-cyan-600 dark:text-cyan-400' : ''}"
                >
                  {seg}
                </button>
              {/each}
            </div>
          </div>
        {/if}

          <!-- Workspace Switcher & Presets Dropdown Menu -->
          {#if showBookmarksDropdown}
            <!-- Backdrop -->
            <div
              class="fixed inset-0 z-40"
              onclick={() => (showBookmarksDropdown = false)}
              role="presentation"
            ></div>

            <div class="absolute left-2 top-8 z-50 w-72 bg-white dark:bg-[#1a1a1f] border border-neutral-200 dark:border-neutral-800 rounded-xl shadow-2xl p-2 text-xs font-sans text-neutral-800 dark:text-neutral-200 animate-in fade-in zoom-in-95 duration-100">
              <div class="px-2 py-1 text-[10px] font-semibold tracking-wider text-neutral-400 uppercase flex items-center justify-between">
                <span>📁 {t('editor.workspaces')}</span>
                <span class="text-[9px] font-mono opacity-60">{customWorkspaces.length} {t('editor.itemsCount', { count: customWorkspaces.length })}</span>
              </div>

              <!-- List of Saved Workspaces -->
              <div class="max-h-44 overflow-y-auto space-y-0.5 my-1">
                {#if customWorkspaces.length === 0}
                  <div class="px-3 py-2 text-[11px] text-neutral-400 dark:text-neutral-500 italic text-center">
                    Belum ada workspace tersimpan.
                  </div>
                {:else}
                  {#each customWorkspaces as ws (ws.id)}
                    <div class="flex items-center justify-between group rounded-lg hover:bg-neutral-100 dark:hover:bg-neutral-800/70 px-2 py-1.5 transition-colors">
                      <button
                        type="button"
                        onclick={() => {
                          openCustomWorkspace(ws);
                          showBookmarksDropdown = false;
                        }}
                        class="flex items-center gap-2 truncate text-left flex-1"
                        title={ws.name}
                      >
                        <span class="text-cyan-500 shrink-0">⚡</span>
                        <div class="truncate">
                          <div class="font-medium text-xs truncate {activeWorkspace?.id === ws.id ? 'text-cyan-600 dark:text-cyan-400 font-bold' : ''}">{ws.name}</div>
                          <div class="text-[10px] text-neutral-400 truncate font-mono">{ws.folders.length} folder ({ws.folders.map(f => f.split('/').pop()).join(', ')})</div>
                        </div>
                      </button>
                      <button
                        type="button"
                        onclick={(e) => {
                          e.stopPropagation();
                          deleteCustomWorkspace(ws.id);
                        }}
                        class="opacity-0 group-hover:opacity-100 p-1 text-neutral-400 hover:text-red-500 rounded transition-all shrink-0"
                        title={t('editor.deleteWorkspace')}
                      >
                        <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                        </svg>
                      </button>
                    </div>
                  {/each}
                {/if}
              </div>

              <div class="border-t border-neutral-100 dark:border-neutral-800 pt-1 mt-1 space-y-0.5">
                <!-- New Workspace (Empty) -->
                <button
                  type="button"
                  onclick={() => {
                    createNewEmptyWorkspace();
                    showBookmarksDropdown = false;
                  }}
                  class="w-full flex items-center gap-2 px-2 py-1.5 rounded-lg text-left text-[11px] text-cyan-600 dark:text-cyan-400 hover:bg-cyan-500/10 transition-colors"
                >
                  <span>✨</span>
                  <span>{t('editor.newWorkspace')} ({t('editor.emptyWorkspacePrompt').replace('.', '').trim()})</span>
                </button>

                <!-- Add Folder to Workspace -->
                <button
                  type="button"
                  onclick={() => {
                    showBookmarksDropdown = false;
                    addFolderToCurrentWorkspace();
                  }}
                  class="w-full flex items-center gap-2 px-2 py-1.5 rounded-lg text-left text-[11px] text-emerald-600 dark:text-emerald-400 hover:bg-emerald-500/10 transition-colors"
                >
                  <span>➕</span>
                  <span>{t('editor.addFolderToWorkspace')}</span>
                </button>

                <!-- Open Single Folder -->
                <button
                  type="button"
                  onclick={() => {
                    showBookmarksDropdown = false;
                    openWorkspaceFolder();
                  }}
                  class="w-full flex items-center gap-2 px-2 py-1.5 rounded-lg text-left text-[11px] text-neutral-600 dark:text-neutral-300 hover:bg-neutral-100 dark:hover:bg-neutral-800 transition-colors"
                >
                  <span>📂</span>
                  <span>{t('editor.openSingleFolder', { default: 'Buka Satu Folder Biasa (Single-root)' })}</span>
                </button>

                <!-- Formasi Template Kustom -->
                <button
                  type="button"
                  onclick={() => {
                    showBookmarksDropdown = false;
                    showFormationModal = true;
                  }}
                  class="w-full flex items-center gap-2 px-2 py-1.5 rounded-lg text-left text-[11px] text-purple-600 dark:text-purple-400 hover:bg-purple-500/10 transition-colors"
                >
                  <span>🏗️</span>
                  <span>{t('editor.createFolderTemplate')}</span>
                </button>
              </div>
            </div>
          {/if}
      {/if}

      <!-- Scrollable File / Vault Tree -->
      <div
        class="flex-1 overflow-y-auto p-2 space-y-0.5 text-xs font-mono scrollbar-none"
        oncontextmenu={openSidebarBackgroundContextMenu}
        role="presentation"
      >
        <!-- ===== Search Panel ===== -->
        {#if panelIsSearch}
          <div class="p-1 space-y-2">
            <input
              type="text"
              bind:value={searchQuery}
              oninput={scheduleSearch}
              placeholder={t('editor.searchPlaceholder')}
              class="w-full px-2.5 py-1.5 rounded-lg bg-neutral-200/70 dark:bg-neutral-800 border border-neutral-300 dark:border-neutral-700 text-[11px] font-mono text-neutral-800 dark:text-neutral-200 placeholder-neutral-400 focus:outline-none focus:ring-1 focus:ring-cyan-500"
            />
            <div class="space-y-0.5 min-h-0 flex-1">
              {#if isSearching}
                <div class="px-2 py-3 text-center text-[10px] text-neutral-400">…</div>
              {:else if searchResults.length === 0}
                <div class="px-2 py-3 text-center text-[10px] text-neutral-400">
                  {searchQuery ? t('editor.searchNoMatch') : t('editor.searchAllDocs')}
                </div>
              {:else}
                <div class="px-2 py-1 text-[10px] font-semibold uppercase tracking-wide text-neutral-500 dark:text-neutral-400 flex justify-between">
                  <span>{t('editor.searchMatches', { count: searchResults.length })}</span>
                </div>
                {#each searchResults.slice(0, 60) as r (r.path + ':' + r.line)}
                  <button
                    type="button"
                    onclick={() => openSearchResult(r)}
                    class="w-full text-left px-2 py-1.5 rounded-lg hover:bg-cyan-500/10 hover:text-cyan-600 dark:hover:text-cyan-400 transition-colors group"
                  >
                    <div class="flex items-center gap-1 text-[10px] font-semibold text-neutral-500 dark:text-neutral-400 group-hover:text-cyan-600 dark:group-hover:text-cyan-400">
                      <span class="truncate">{r.title}</span>
                      <span class="ml-auto text-neutral-400 font-mono shrink-0">:L{r.line}</span>
                    </div>
                    <div class="truncate text-[11px] text-neutral-600 dark:text-neutral-300 mt-0.5">{r.snippet}</div>
                  </button>
                {/each}
              {/if}
            </div>
          </div>
        {/if}

        <!-- ===== Bookmarks Panel ===== -->
        {#if panelIsBookmarks}
          <div class="space-y-0.5">
            <div class="px-2 py-1 text-[10px] font-semibold uppercase tracking-wide text-amber-500">⭐ {t('editor.folderBookmarks')}</div>
            {#if folderBookmarks.length === 0}
              <div class="px-2 py-3 text-center text-[10px] text-neutral-400">
                {t('editor.noBookmarks')}
              </div>
            {:else}
              {#each folderBookmarks as b (b.path)}
                <div class="flex items-center gap-1.5 px-2 py-1.5 rounded-lg hover:bg-amber-500/10 transition-colors group">
                  <button
                    type="button"
                    onclick={() => loadDirectory(b.path)}
                    class="flex items-center gap-1.5 truncate text-left flex-1 text-[11px] text-neutral-700 dark:text-neutral-300 hover:text-amber-600 dark:hover:text-amber-400"
                  >
                    <span class="shrink-0">📌</span>
                    <span class="truncate">{b.name}</span>
                  </button>
                  <button
                    type="button"
                    onclick={() => removeBookmark(b.id)}
                    class="opacity-0 group-hover:opacity-100 p-0.5 text-neutral-400 hover:text-red-500 transition-all shrink-0"
                    title={t('a11y.remove')}
                  >
                    ✕
                  </button>
                </div>
              {/each}
            {/if}
            <button
              type="button"
              onclick={addFolderToCurrentWorkspace}
              class="w-full mt-1 px-2 py-1.5 rounded-lg text-[11px] font-medium text-cyan-600 dark:text-cyan-400 hover:bg-cyan-500/10 transition-colors text-left"
            >
              + {t('editor.addFolderToWorkspace')}
            </button>
          </div>
        {/if}

        <!-- ===== Knowledge Map Panel ===== -->
        {#if panelIsKnowledge}
          <div class="space-y-2 p-1">
            <div class="text-[10px] font-semibold uppercase tracking-wide text-purple-500 dark:text-purple-400">{t('nav.knowledge')}</div>
            {#if knowledgeIndex}
              {@const g = graphData(knowledgeIndex)}
              <div class="text-[11px] text-neutral-500 dark:text-neutral-400 px-1">
                {g.nodes.length} docs · {g.edges.length} links
              </div>
              <!-- Centered on the active doc: show its outgoing + incoming links -->
              {#if currentFilePath && !currentFilePath.startsWith('vault://')}
                {@const links = buildKnowledgeLinks(currentFilePath)}
                <div class="rounded-lg border border-neutral-200 dark:border-neutral-800 bg-white dark:bg-[#161616] p-2 space-y-2">
                  <div class="flex items-center gap-1.5 text-[11px] font-semibold text-neutral-700 dark:text-neutral-200">
                    <span class="text-purple-500">◉</span>
                    <span class="truncate">{currentNoteName}</span>
                  </div>
                  <div>
                    <div class="text-[10px] font-semibold uppercase tracking-wide text-cyan-500 px-1 mb-0.5">Outgoing ({links.outgoing.length})</div>
                    {#each links.outgoing as target (target)}
                      <button
                        type="button"
                        onclick={() => openNoteByRelName(target)}
                        class="w-full text-left px-2 py-1 rounded-md text-[11px] text-neutral-600 dark:text-neutral-300 hover:bg-cyan-500/10 hover:text-cyan-600 dark:hover:text-cyan-400 transition-colors truncate"
                      >
                        → {target}
                      </button>
                    {:else}
                      <div class="px-2 py-1 text-[10px] text-neutral-400">No outgoing links</div>
                    {/each}
                  </div>
                  <div>
                    <div class="text-[10px] font-semibold uppercase tracking-wide text-amber-500 px-1 mb-0.5">Backlinks ({links.incoming.length})</div>
                    {#each links.incoming as src (src)}
                      <button
                        type="button"
                        onclick={() => openNoteByRelName(src)}
                        class="w-full text-left px-2 py-1 rounded-md text-[11px] text-neutral-600 dark:text-neutral-300 hover:bg-amber-500/10 hover:text-amber-600 dark:hover:text-amber-400 transition-colors truncate"
                      >
                        ← {src}
                      </button>
                    {:else}
                      <div class="px-2 py-1 text-[10px] text-neutral-400">No backlinks</div>
                    {/each}
                  </div>
                </div>
              {/if}
              <div class="rounded-lg border border-neutral-200 dark:border-neutral-800 overflow-hidden relative">
                <GraphView
                  open={true}
                  index={knowledgeIndex}
                  currentKey={currentNoteKey || ''}
                  onOpen={(path: string) => openNoteByPath(path)}
                  onClose={() => setActiveSidebarPanel('files')}
                />
              </div>
            {:else}
              <div class="px-2 py-4 text-center text-[10px] text-neutral-400">{t('ui.knowledge.noIndex')}</div>
            {/if}
          </div>
        {/if}

        {#if isVaultMode}
          {#each vaultDocs as doc (doc.id)}
            <button
              draggable="true"
              ondragstart={(e) => {
                if (e.dataTransfer) {
                  const payload = JSON.stringify({
                    path: `vault://${doc.id}`,
                    name: doc.title,
                    isVault: true,
                    content: doc.content || '',
                  });
                  e.dataTransfer.setData('application/x-camark-file', payload);
                  e.dataTransfer.setData('text/plain', `vault://${doc.id}`);
                  e.dataTransfer.effectAllowed = 'copyMove';
                }
              }}
              onclick={() => openVaultDoc(doc)}
              class="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-lg text-left transition-colors cursor-grab active:cursor-grabbing {currentFilePath === `vault://${doc.id}` ? 'bg-amber-500/15 text-amber-600 dark:text-amber-300 font-medium' : 'text-neutral-600 dark:text-neutral-400 hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60 hover:text-neutral-900 dark:hover:text-white'}"
            >
              <svg class="w-3.5 h-3.5 text-amber-500 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4h8z" />
              </svg>
              <span class="truncate">{doc.title}</span>
            </button>
          {/each}
          {#if vaultDocs.length === 0}
            <div class="p-4 flex flex-col items-center gap-3 text-center text-neutral-400 dark:text-neutral-500 text-[11px]">
              <span>{t('editor.noVaultNotes')}</span>
              <button
                type="button"
                onclick={() => triggerNewFile()}
                class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[11px] font-semibold border border-amber-500/40 bg-amber-500/10 text-amber-700 dark:text-amber-300 hover:bg-amber-500/20 transition-colors"
              >
                <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 5v14m-7-7h14" /></svg>
                {t('ui.vaultEmpty.create')}
              </button>
            </div>
          {/if}
        {:else}
          <!-- Pinned Favorites Section -->
          {#if activeWorkspace?.favoritePaths && activeWorkspace.favoritePaths.length > 0}
            <div class="mb-2 pb-1.5 border-b border-neutral-200 dark:border-neutral-800/80">
              <div class="px-2 py-0.5 text-[10px] font-semibold text-amber-500 uppercase flex items-center justify-between">
                <span>⭐ {t('editor.favoriteItems')}</span>
                <span class="text-[9px] opacity-60 font-mono">{activeWorkspace.favoritePaths.length}</span>
              </div>
              <div class="space-y-0.5 mt-1">
                {#each activeWorkspace.favoritePaths as fav (fav.path)}
                  <div class="flex items-center justify-between group rounded hover:bg-neutral-200/50 dark:hover:bg-neutral-800/50 px-2 py-1 transition-colors">
                    <button
                      type="button"
                      onclick={() => {
                        if (fav.is_dir) {
                          loadDirectory(fav.path);
                        } else {
                          openFile({ name: fav.name, path: fav.path, is_dir: false });
                        }
                      }}
                      class="flex items-center gap-1.5 truncate text-left flex-1"
                      title={fav.path}
                    >
                      <span class="text-xs">{fav.is_dir ? '📂' : '📄'}</span>
                      <span class="truncate text-neutral-700 dark:text-neutral-300 font-medium {currentFilePath === fav.path ? 'text-cyan-500 font-bold' : ''}">{fav.name}</span>
                    </button>
                    <button
                      type="button"
                      onclick={() => unpinFavorite(fav.path)}
                      class="opacity-0 group-hover:opacity-100 p-0.5 text-neutral-400 hover:text-red-500 rounded transition-all shrink-0"
                      title="{t('editor.unpinFavorite')}"
                    >
                      <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                      </svg>
                    </button>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          <!-- Empty Workspace State (Zed / VS Code style) -->
          {#if fileTree.length === 0}
            <div class="p-4 flex flex-col items-center justify-center text-center text-neutral-400 dark:text-neutral-500 my-auto">
              <span class="text-2xl mb-2">📁</span>
              <p class="text-xs font-semibold text-neutral-700 dark:text-neutral-300 mb-1">{t('editor.emptyWorkspacePrompt')}</p>
              <p class="text-[11px] leading-relaxed mb-4 max-w-[200px] text-neutral-500 dark:text-neutral-400">
                {t('editor.emptyWorkspaceHint')}
              </p>
              <button
                type="button"
                onclick={addFolderToCurrentWorkspace}
                class="px-3 py-1.5 rounded-xl bg-cyan-600 hover:bg-cyan-500 text-white font-medium text-xs flex items-center gap-1.5 shadow-md shadow-cyan-600/20 transition-all cursor-pointer"
              >
                <span>➕</span>
                <span>{t('editor.addFolderToWorkspace')}</span>
              </button>
            </div>
          {:else}
            {#each fileTree as node (node.path)}
              <FileTreeNode
                {node}
                depth={0}
                {currentFilePath}
                selectedNodePath={selectedFileNode?.path}
                {expandedDirs}
                onOpenFile={openFile}
                onToggleDir={toggleDir}
                onSelectNode={handleSelectNode}
                onContextMenu={openFileContextMenu}
                onQuickNewFile={handleQuickNewFile}
                onQuickNewFolder={handleQuickNewFolder}
                onDropOnDir={moveNodeToDir}
              />
            {/each}
          {/if}
        {/if}
      </div>
    </aside>

    <!-- Editor Pane (CodeMirror 6 with Format Toolbar & Zen Mode) -->
    <main
      class="flex-1 min-h-0 min-w-0 flex flex-col overflow-hidden relative {viewMode === 'live' ? 'bg-white dark:bg-[#0c1017] bg-[linear-gradient(to_right,#00000006_1px,transparent_1px),linear-gradient(to_bottom,#00000006_1px,transparent_1px)] dark:bg-[linear-gradient(to_right,#ffffff05_1px,transparent_1px),linear-gradient(to_bottom,#ffffff05_1px,transparent_1px)] bg-[size:56px_56px]' : 'bg-neutral-50 dark:bg-[#0f141c]'} {viewMode === 'split' ? 'border-r border-neutral-200 dark:border-neutral-800' : ''} {viewMode === 'preview' ? 'hidden' : 'flex'}"
    >
      <!-- Format Toolbar Above Editor -->
      <MarkdownFormatToolbar
        {editorView}
        {isZenMode}
        {isOutlineOpen}
        onToggleZen={handleToggleZen}
        onToggleOutline={() => toggleOutline()}
        onTogglePresentation={async () => {
          if (!(await invoke('verify_pro_feature', { feature: 'presentation' }).then(() => true).catch(() => false))) {
            showToast(t('pro.presentationExclusive'), 'error');
            return;
          }
          isPresentationOpen = true;
        }}
        onFormatDocumentTable={handleFormatDocumentTable}
      />

      <!-- Split Comparison Toggle Button (Compared side by side) -->
      <div class="px-3 py-1 border-b border-neutral-200 dark:border-neutral-800/80 flex items-center justify-between bg-neutral-50 dark:bg-[#0f141c] text-[10px] font-mono shrink-0">
        <button
          type="button"
          onclick={() => toggleSplitCompare()}
          class="flex items-center gap-1.5 px-2 py-0.5 rounded text-[10px] font-mono text-neutral-500 dark:text-neutral-400 hover:text-cyan-600 dark:hover:text-cyan-400 hover:bg-cyan-500/10 transition-colors cursor-pointer"
          title={t('editor.splitCompareHint')}
        >
          <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 17V7m0 10h11m-11-10h11M4 5h16a1 1 0 011 1v12a1 1 0 01-1 1H4a1 1 0 01-1-1V6a1 1 0 011-1z" />
          </svg>
          <span>{isCompareMode ? t('editor.closeSplit') : t('editor.splitCompare')}</span>
        </button>

        {#if isCompareMode}
          <span class="text-neutral-400 truncate max-w-[200px]">{t('editor.comparingWith')} {compareTitle}</span>
        {/if}
      </div>

      <!-- CodeMirror Editor Viewport (no overflow-auto or padding that would push gutters out of alignment) -->
      <div
        bind:this={editorElement}
        ondrop={handleEditorDrop}
        ondragover={handleEditorDragOver}
        class="flex-1 min-h-0 h-full w-full overflow-hidden {viewMode === 'live' ? 'cm-live-mode max-w-4xl w-full mx-auto' : ''} {isZenMode ? 'max-w-3xl mx-auto w-full pt-12 pb-32' : ''}"
      ></div>

      <!-- Floating Contextual AI Action Bar on Text Selection -->
      {#if selectedText.trim().length > 0}
        <div class="absolute bottom-6 left-1/2 -translate-x-1/2 z-30">
          <ContextualAiActionBar
            {selectedText}
            onApplyResult={handleApplyAiResult}
            onClose={() => {
              selectedText = '';
              selectionRange = null;
            }}
          />
        </div>
      {/if}
    </main>

    <!-- Live Preview Pane with Synchronized Scrolling (hardware-accelerated) -->
    <section
      bind:this={previewElement}
      onscroll={viewMode === 'split' ? syncScrollPreviewToEditor : undefined}
      onclick={handlePreviewClick}
      class="preview-scroll-accel flex-1 min-w-0 bg-white dark:bg-[#0c1017] {isHtmlFile(currentFilePath) ? '!p-0 overflow-hidden' : isSvgFile(currentFilePath) ? 'p-4 sm:p-6 overflow-y-auto' : (showSplitPreview ? 'p-0 overflow-hidden' : 'p-8 sm:p-10 overflow-y-auto')} markdown-preview max-w-none select-text overscroll-contain will-change-[scroll-position] bg-[linear-gradient(to_right,#00000006_1px,transparent_1px),linear-gradient(to_bottom,#00000006_1px,transparent_1px)] dark:bg-[linear-gradient(to_right,#ffffff05_1px,transparent_1px),linear-gradient(to_bottom,#ffffff05_1px,transparent_1px)] bg-[size:56px_56px] {viewMode === 'editor' || viewMode === 'live' || isZenMode ? 'hidden' : 'block'} relative"
    >
      <!-- Split Compare Toggle (visible in Preview/Split mode) -->
      {#if viewMode === 'preview' || viewMode === 'split'}
        <div class="absolute top-2 left-2 z-20 flex items-center gap-1">
          <button
            type="button"
            onclick={(e) => { e.stopPropagation(); toggleSplitCompare(); }}
            class="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold transition-colors shadow-md cursor-pointer
              {isCompareMode
                ? 'bg-cyan-600 hover:bg-cyan-500 text-white'
                : 'bg-neutral-800/90 hover:bg-neutral-700 text-neutral-200 border border-neutral-600'}"
            title={t('editor.splitCompareHint')}
          >
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 17V7m0 10h11m-11-10h11M4 5h16a1 1 0 011 1v12a1 1 0 01-1 1H4a1 1 0 01-1-1V6a1 1 0 011-1z" />
            </svg>
            <span>{isCompareMode ? t('editor.closeSplit') : t('editor.splitCompare')}</span>
          </button>
          {#if isCompareMode}
            <span class="px-2 py-1 rounded-lg text-[10px] font-mono bg-neutral-800/90 text-neutral-400 shadow-md truncate max-w-[160px]">
              {t('editor.comparingWith')} {compareTitle}
            </span>
          {/if}
        </div>
      {/if}
      {#if isHtmlFile(currentFilePath)}
        <div class="w-full h-full flex flex-col bg-white dark:bg-[#111111] overflow-hidden">
          <div class="h-8 px-3 bg-neutral-100 dark:bg-[#161616] border-b border-neutral-200 dark:border-neutral-800 flex items-center justify-between text-xs text-neutral-500 font-mono select-none shrink-0 no-print">
            <span class="flex items-center gap-1.5 text-cyan-600 dark:text-cyan-400 font-semibold text-[11px]">
              <span class="w-2 h-2 rounded-full bg-emerald-400 animate-pulse"></span>
              <span>LIVE WEB PREVIEW</span>
            </span>
            <span class="text-[10px] text-neutral-400">Sandboxed HTML Canvas</span>
          </div>
          <iframe
            title={t('a11y.liveWebPreview')}
            srcdoc={rawMarkdown}
            sandbox="allow-scripts allow-forms allow-modals"
            class="w-full flex-1 border-0 bg-white"
          ></iframe>
        </div>
      {:else if isSvgFile(currentFilePath)}
        <div class="w-full h-full flex flex-col items-center justify-center min-h-[400px]">
          <div class="p-6 sm:p-8 rounded-2xl bg-neutral-100 dark:bg-neutral-900/90 border border-neutral-200 dark:border-neutral-800 shadow-xl max-w-2xl w-full flex flex-col items-center gap-4">
            <div class="w-full flex items-center justify-between text-xs font-mono text-neutral-500 pb-2 border-b border-neutral-200 dark:border-neutral-800">
              <span class="font-semibold text-cyan-600 dark:text-cyan-400 flex items-center gap-1.5">
                <svg class="w-4 h-4 text-purple-400" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <polygon points="12 2 2 7 12 12 22 7 12 2"></polygon>
                  <polyline points="2 17 12 22 22 17"></polyline>
                  <polyline points="2 12 12 17 22 12"></polyline>
                </svg>
                <span>Vector SVG Canvas</span>
              </span>
              <span class="text-[10px] px-2 py-0.5 rounded bg-purple-500/10 text-purple-400 border border-purple-500/20 font-bold">SVG</span>
            </div>

            <!-- Checkerboard Transparent Backdrop Canvas for Graphic Preview -->
            <div class="w-full flex items-center justify-center p-8 rounded-xl border border-neutral-300/80 dark:border-neutral-800 bg-[linear-gradient(45deg,#ccc_25%,transparent_25%),linear-gradient(-45deg,#ccc_25%,transparent_25%),linear-gradient(45deg,transparent_75%,#ccc_75%),linear-gradient(-45deg,transparent_75%,#ccc_75%)] dark:bg-[linear-gradient(45deg,#1f1f1f_25%,transparent_25%),linear-gradient(-45deg,#1f1f1f_25%,transparent_25%),linear-gradient(45deg,transparent_75%,#1f1f1f_75%),linear-gradient(-45deg,transparent_75%,#1f1f1f_75%)] bg-[size:16px_16px] bg-[position:0_0,0_8px,8px_-8px,-8px_0] overflow-auto">
              <div class="max-w-full max-h-[500px] flex items-center justify-center drop-shadow-md svg-graphic-wrapper">
                {@html renderedSvgHtml}
              </div>
            </div>
          </div>
        </div>
      {:else if isPdfFile(currentFilePath)}
        <div class="w-full h-full flex flex-col bg-white dark:bg-[#111111] overflow-hidden">
          <div class="h-8 px-3 bg-neutral-100 dark:bg-[#161616] border-b border-neutral-200 dark:border-neutral-800 flex items-center justify-between text-xs text-neutral-500 font-mono select-none shrink-0">
            <span class="flex items-center gap-1.5 text-rose-500 dark:text-rose-400 font-semibold text-[11px]">
              <span class="w-2 h-2 rounded-full bg-rose-500 animate-pulse"></span>
              <span>PDF RENDERER</span>
            </span>
            <span class="text-[10px] text-neutral-400 truncate">{currentDocTitle}</span>
          </div>
          {#if binaryPreviewData}
            <PdfViewer dataUrl={binaryPreviewData} title={currentDocTitle} />
          {:else}
            <div class="flex-1 flex flex-col items-center justify-center p-8 gap-4 bg-white">
              <span class="text-5xl">📕</span>
              <div class="text-center space-y-1">
                <p class="text-sm font-bold text-neutral-800 dark:text-neutral-200">{currentDocTitle}</p>
                <p class="text-xs text-neutral-400 font-mono">PDF Document ({(currentFilePath?.split('/').pop())})</p>
              </div>
            </div>
          {/if}
          <div class="px-3 py-2 bg-neutral-100 dark:bg-[#161616] border-t border-neutral-200 dark:border-neutral-800 flex items-center gap-2 text-[11px] shrink-0">
            <button
              type="button"
              class="px-3 py-1 rounded bg-rose-600 hover:bg-rose-500 text-white text-[11px] font-semibold transition-colors"
              onclick={() => handleOpenFileNativeApp(currentFilePath!)}
            >
              {t('editor.openPdfInViewer')}
            </button>
            <button
              type="button"
              class="px-3 py-1 rounded bg-neutral-600 hover:bg-neutral-500 text-white text-[11px] font-semibold transition-colors"
              onclick={() => handleRevealFile(currentFilePath!)}
            >
              {t('editor.revealInFileManager')}
            </button>
          </div>
        </div>
      {:else if isOfficeFile(currentFilePath)}
        <div class="w-full h-full flex flex-col bg-white dark:bg-[#111111] overflow-hidden">
          <div class="h-8 px-3 bg-neutral-100 dark:bg-[#161616] border-b border-neutral-200 dark:border-neutral-800 flex items-center justify-between text-xs text-neutral-500 font-mono select-none shrink-0">
            <span class="flex items-center gap-1.5 text-amber-500 dark:text-amber-400 font-semibold text-[11px]">
              <span class="w-2 h-2 rounded-full bg-amber-500 animate-pulse"></span>
              <span>OFFICE DOCUMENT</span>
            </span>
            <span class="text-[10px] text-neutral-400 truncate">{currentDocTitle}</span>
          </div>
          <div class="flex-1 flex flex-col items-center justify-center p-6 gap-3 text-neutral-400 bg-white">
            <span class="text-4xl">📄</span>
            <p class="text-xs font-mono">{currentDocTitle?.split('.').pop()?.toUpperCase()} Document</p>
            <button
              type="button"
              class="px-3 py-1.5 rounded-lg bg-amber-600 hover:bg-amber-500 text-white text-xs font-semibold transition-colors"
              onclick={() => handleOpenFileNativeApp(currentFilePath!)}
            >
              {t('editor.openOfficeInApp')}
            </button>
          </div>
        </div>
      {:else}
        {#if showSplitPreview}
          <!-- Split side-by-side: Document A (left) + Document B (right) -->
          <div class="flex w-full h-full overflow-hidden">
            <div class="w-1/2 min-w-0 overflow-y-auto p-4">
              <div bind:this={previewContainer} class="preview-blocks-container" data-preview-pane="compare-a"></div>
            </div>
            <div class="w-1/2 min-w-0 border-l border-neutral-200 dark:border-neutral-800 overflow-y-auto">
              <div class="h-8 px-3 bg-neutral-100 dark:bg-[#161616] border-b border-neutral-200 dark:border-neutral-800 flex items-center justify-between text-xs font-mono text-neutral-500 select-none sticky top-0 z-10">
                <span class="truncate">📄 {compareTitle}</span>
                <button
                  type="button"
                  onclick={(e) => { e.stopPropagation(); toggleSplitCompare(); }}
                  class="text-neutral-400 hover:text-rose-500 transition-colors shrink-0"
                  title={t('editor.closeComparison')}
                >
                  <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                  </svg>
                </button>
              </div>
              <div class="p-4 markdown-preview">
                {#if compareContent.startsWith('data:')}
                  <iframe title={t('a11y.compareBinaryPreview')} src={compareContent} class="w-full min-h-[400px] border-0 bg-white"></iframe>
                {:else}
                  {@html compareHtml}
                {/if}
              </div>
            </div>
          </div>
        {:else}
          <div bind:this={previewContainer} class="preview-blocks-container" data-preview-pane="main"></div>
        {/if}
      {/if}

      <!-- Split Comparison Pane (fallback for editor mode, non-preview) -->
      {#if isCompareMode && compareTabId && !showSplitPreview}
        <div class="border-l border-neutral-200 dark:border-neutral-800 flex-1 min-w-[320px] flex flex-col bg-neutral-50 dark:bg-[#0f141c]">
          <div class="h-8 px-3 bg-neutral-100 dark:bg-[#161616] border-b border-neutral-200 dark:border-neutral-800 flex items-center justify-between text-xs font-mono text-neutral-500 shrink-0 select-none">
            <span class="truncate">📄 Perbandingan (Compare): {compareTitle}</span>
            <button
              type="button"
              onclick={() => toggleSplitCompare()}
              class="text-neutral-400 hover:text-rose-500 transition-colors shrink-0"
              title={t('ui.page.closeCompare')}
            >
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
              </svg>
            </button>
          </div>
          <div class="flex-1 overflow-hidden flex flex-col bg-white">
            {#if compareContent.startsWith('data:')}
              <iframe title={t('a11y.splitBinaryPreview')} src={compareContent} class="w-full flex-1 border-0 bg-white"></iframe>
            {:else}
              <div class="w-full h-full overflow-y-auto p-4 font-mono text-xs text-neutral-700 dark:text-neutral-300 whitespace-pre-wrap select-text">
                {compareContent}
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </section>

    <!-- Live Document Outline Drawer -->
    <KnowledgePanel
      open={showKnowledge}
      noteName={currentNoteName}
      backlinks={currentBacklinks}
      mentions={currentMentions}
      tags={tagList}
      indexing={isIndexing}
      onOpen={(path, line) => openPathAtLine(path, line)}
      onLinkMention={linkMention}
      onClose={() => (showKnowledge = false)}
    />
    <OutlineDrawer
      isOpen={isOutlineOpen && !isZenMode}
      {rawMarkdown}
      onJumpToHeading={handleJumpToHeading}
      onClose={() => setIsOutlineOpen(false)}
    />
  </div>

  <!-- Fullscreen Presentation Slides Modal (PRO) -->
  <PresentationModal
    isOpen={isPresentationOpen}
    {rawMarkdown}
    docTitle={currentDocTitle}
    onClose={() => (isPresentationOpen = false)}
  />

  <QuickSwitcher
    open={showSwitcher}
    items={switcherItems}
    recent={recentPaths}
    onPick={(item) => {
      showSwitcher = false;
      openPathAtLine(item.path);
    }}
    onCreate={createNoteFromSwitcher}
    onClose={() => (showSwitcher = false)}
  />
  <GraphView
    open={showGraph}
    index={knowledgeIndex}
    currentKey={currentNoteKey}
    onOpen={(path) => {
      showGraph = false;
      openPathAtLine(path);
    }}
    onClose={() => (showGraph = false)}
  />
  {#if lightboxSrc}
    <div class="fixed inset-0 z-[70] bg-black/85 flex items-center justify-center p-6 cursor-zoom-out" role="presentation" onclick={() => (lightboxSrc = null)}>
      <img src={lightboxSrc} alt="" class="max-w-full max-h-full object-contain rounded shadow-2xl" />
    </div>
  {/if}

  <!-- Sleek Status Bar in Card Footer -->
  <footer class="h-7 border-t border-neutral-200 dark:border-neutral-800 bg-neutral-100 dark:bg-[#111111] px-3 sm:px-4 flex items-center justify-between text-[11px] font-mono text-neutral-500 dark:text-neutral-400 z-10 shrink-0 select-none no-print">
    <div class="flex items-center gap-3 sm:gap-4 truncate">
      <span>{t('editor.words')}: <strong class="text-neutral-800 dark:text-neutral-200">{wordCount}</strong></span>
      <span class="hidden sm:inline">{t('editor.chars')}: <strong class="text-neutral-800 dark:text-neutral-200">{charCount}</strong></span>
      <span>{t('editor.lines')}: <strong class="text-neutral-800 dark:text-neutral-200">{lineCount}</strong></span>
      <span class="hidden md:inline">{t('editor.readTime')}: ~{readingTimeMin} {t('editor.minutes')}</span>
      <button type="button" class="hover:text-cyan-400" title={t('a11y.knowledge')} onclick={() => (showKnowledge = !showKnowledge)}>🔗 {currentBacklinks.length}</button>
      <button type="button" class="hover:text-cyan-400 hidden sm:inline" title={t('a11y.graphShortcut')} onclick={() => (showGraph = true)}>Graph</button>
      <button type="button" class="hover:text-cyan-400 hidden sm:inline" title={t('a11y.quickSwitcherShortcut')} onclick={() => (showSwitcher = true)}>Ctrl+O</button>
    </div>

    <div class="flex items-center gap-3 shrink-0">
      <button
        type="button"
        onclick={() => toggleOutline()}
        class="flex items-center gap-1.5 px-2 py-0.5 rounded text-[10px] transition-colors cursor-pointer {isOutlineOpen ? 'bg-cyan-500/20 text-cyan-600 dark:text-cyan-400 font-medium' : 'hover:bg-neutral-200 dark:hover:bg-neutral-800 text-neutral-600 dark:text-neutral-400'}"
        title={t('a11y.toggleHeadingNavigator')}
      >
        <svg class="w-3 h-3 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 6h16M4 12h10M4 18h14" />
        </svg>
        <span>Outline</span>
      </button>
      <span class="px-2 py-0.5 rounded text-[10px] bg-neutral-200 dark:bg-neutral-800 text-neutral-600 dark:text-neutral-300">
        {isVaultMode ? t('editor.vaultStorageLabel') : t('editor.fileStorageLabel')}
      </span>
      <span class="hidden sm:inline">UTF-8</span>
      <span class="flex items-center gap-1.5" title={t('a11y.storageEngine')}>
        <span class="w-1.5 h-1.5 rounded-full bg-emerald-500 shadow-[0_0_5px_rgba(16,185,129,0.8)]"></span>
        <span class="text-emerald-600 dark:text-emerald-400 font-medium">Local-First</span>
      </span>
    </div>
  </footer>

  <!-- Custom Floating Tab Context Menu -->
  {#if tabContextMenu.open && tabContextMenu.tab}
    <!-- Backdrop for dismissing -->
    <div
      role="presentation"
      class="fixed inset-0 z-50 bg-transparent cursor-default"
      onclick={closeTabContextMenu}
      oncontextmenu={(e) => { e.preventDefault(); closeTabContextMenu(); }}
    ></div>

    <!-- Menu Panel (CAUI Theme) -->
    <div
      role="menu"
      tabindex="-1"
      class="fixed z-50 w-52 py-1 bg-neutral-900 border border-neutral-700/80 rounded-xl shadow-2xl shadow-black/80 text-xs font-sans text-neutral-300 select-none animate-in fade-in duration-75 overflow-hidden"
      style="left: {tabContextMenu.x}px; top: {tabContextMenu.y}px;"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => { if (e.key === 'Escape') closeTabContextMenu(); }}
    >
      <button
        type="button"
        role="menuitem"
        onclick={() => handleContextMenuAction('close')}
        class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
      >
        <span>{t('editor.closeTab')}</span>
        <span class="text-[10px] text-neutral-500 font-mono">Ctrl+W</span>
      </button>

      {#if tabs.length > 1}
        <button
          type="button"
          role="menuitem"
          onclick={() => handleContextMenuAction('closeOthers')}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span>{t('editor.closeOtherTabs')}</span>
        </button>

        <button
          type="button"
          role="menuitem"
          onclick={() => handleContextMenuAction('closeRight')}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span>{t('editor.closeTabsToRight')}</span>
        </button>
      {/if}

      <button
        type="button"
        role="menuitem"
        onclick={() => handleContextMenuAction('closeAll')}
        class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-rose-500/15 hover:text-rose-400 transition-colors text-rose-300"
      >
        <span>{t('editor.closeAllTabs')}</span>
      </button>

      <div class="h-px bg-neutral-800 my-1"></div>

      <button
        type="button"
        role="menuitem"
        onclick={() => handleContextMenuAction('copyPath')}
        class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
      >
        <span>{t('editor.copyPath')}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onclick={() => handleContextMenuAction('copyName')}
        class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
      >
        <span>{t('editor.copyName')}</span>
      </button>

      {#if !tabContextMenu.tab.isVault}
        <button
          type="button"
          role="menuitem"
          onclick={() => handleContextMenuAction('reveal')}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span>{t('editor.revealInFileManager')}</span>
        </button>
      {/if}
    </div>
  {/if}

  <!-- Files & Folders Right-Click Context Menu -->
  {#if fileContextMenu.open}
    <!-- Backdrop for dismissing -->
    <div
      role="presentation"
      class="fixed inset-0 z-50 bg-transparent cursor-default"
      onclick={closeFileContextMenu}
      oncontextmenu={(e) => { e.preventDefault(); closeFileContextMenu(); }}
    ></div>

    <!-- Menu Panel (CAUI Theme) -->
    <div
      role="menu"
      tabindex="-1"
      class="fixed z-50 w-56 py-1 bg-neutral-900 border border-neutral-700/80 rounded-xl shadow-2xl shadow-black/80 text-xs font-sans text-neutral-300 select-none animate-in fade-in duration-75 overflow-hidden"
      style="left: {fileContextMenu.x}px; top: {fileContextMenu.y}px;"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => { if (e.key === 'Escape') closeFileContextMenu(); }}
    >
      {#if fileContextMenu.node}
        {@const node = fileContextMenu.node}
        <div class="px-3 py-1.5 text-[11px] font-mono font-semibold text-neutral-400 border-b border-neutral-800 truncate flex items-center gap-1.5">
          {#if node.is_dir}
            <svg class="w-3.5 h-3.5 text-amber-500 shrink-0" fill="currentColor" viewBox="0 0 24 24"><path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z" /></svg>
          {:else}
            <svg class="w-3.5 h-3.5 text-cyan-500 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 12h6m-6 4h6m2 5H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" /></svg>
          {/if}
          <span class="truncate">{node.name}</span>
        </div>

        {#if node.is_dir}
          <button
            type="button"
            role="menuitem"
            onclick={() => triggerNewFile(node.path)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5 text-cyan-500" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" /></svg>
              <span>{t('editor.newFile')}</span>
            </span>
            <span class="text-[10px] text-neutral-500 font-mono">+ File</span>
          </button>

          <button
            type="button"
            role="menuitem"
            onclick={() => triggerNewFolder(node.path)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-amber-500/15 hover:text-amber-400 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5 text-amber-500" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 13h6m-3-3v6m-9 1V7a2 2 0 012-2h4l2 2h6a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" /></svg>
              <span>{t('editor.newFolder')}</span>
            </span>
            <span class="text-[10px] text-neutral-500 font-mono">+ Folder</span>
          </button>

          <div class="h-px bg-neutral-800 my-1"></div>
        {:else}
          <button
            type="button"
            role="menuitem"
            onclick={() => { closeFileContextMenu(); openFile(node); }}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5 text-cyan-400" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 6H6a2 2 0 00-2 2v10a2 2 0 002 2h10a2 2 0 002-2v-4M14 4h6m0 0v6m0-6L10 14" /></svg>
              <span>Open</span>
            </span>
            <span class="text-[10px] text-neutral-500 font-mono">Enter</span>
          </button>

          <div class="h-px bg-neutral-800 my-1"></div>
        {/if}

        <button
          type="button"
          role="menuitem"
          onclick={() => handleCut(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M14.121 14.121L19 19m-7-7l7-7m-7 7l-2.879 2.879a3 3 0 11-4.242-4.242 3 3 0 014.242 0z" /></svg>
            <span>{t('editor.cut')}</span>
          </span>
          <span class="text-[10px] text-neutral-500 font-mono">Ctrl+X</span>
        </button>

        <button
          type="button"
          role="menuitem"
          onclick={() => handleCopy(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z" /></svg>
            <span>{t('editor.copy')}</span>
          </span>
          <span class="text-[10px] text-neutral-500 font-mono">Ctrl+C</span>
        </button>

        {#if node.is_dir}
          <button
            type="button"
            role="menuitem"
            disabled={!fileClipboard}
            onclick={() => handlePaste(node.path)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left disabled:opacity-30 disabled:pointer-events-none hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2" /></svg>
              <span>{t('editor.paste')}</span>
            </span>
            <span class="text-[10px] text-neutral-500 font-mono">Ctrl+V</span>
          </button>
        {/if}

        <button
          type="button"
          role="menuitem"
          onclick={() => handleDuplicate(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 7v8a2 2 0 002 2h6M8 7V5a2 2 0 012-2h4.586a1 1 0 01.707.293l4.414 4.414a1 1 0 01.293.707V15a2 2 0 01-2 2h-2M8 7H6a2 2 0 00-2 2v10a2 2 0 002 2h8a2 2 0 002-2v-2" /></svg>
            <span>{t('editor.duplicate')}</span>
          </span>
          <span class="text-[10px] text-neutral-500 font-mono">Ctrl+D</span>
        </button>

        <div class="h-px bg-neutral-800 my-1"></div>

        <button
          type="button"
          role="menuitem"
          onclick={() => triggerRename(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z" /></svg>
            <span>{t('editor.rename')}</span>
          </span>
          <span class="text-[10px] text-neutral-500 font-mono">F2</span>
        </button>

        <button
          type="button"
          role="menuitem"
          onclick={() => triggerDelete(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-rose-500/15 hover:text-rose-400 text-rose-300 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5 text-rose-400" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" /></svg>
            <span>{t('editor.delete')}</span>
          </span>
          <span class="text-[10px] text-neutral-500 font-mono">Del</span>
        </button>

        <div class="h-px bg-neutral-800 my-1"></div>

        <!-- Pin to Favorites Action -->
        <button
          type="button"
          role="menuitem"
          onclick={() => {
            closeFileContextMenu();
            pinNodeToFavorites(node);
          }}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-amber-500/15 hover:text-amber-400 text-amber-300 transition-colors"
        >
          <span class="flex items-center gap-2">
            <span>⭐</span>
            <span>{t('editor.pinToFavorites')}</span>
          </span>
        </button>

        {#if node.is_dir && multiRootFolders.includes(node.path)}
          <!-- Remove Root from Workspace -->
          <button
            type="button"
            role="menuitem"
            onclick={() => {
              closeFileContextMenu();
              removeFolderFromCurrentWorkspace(node.path);
            }}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-rose-500/15 hover:text-rose-400 text-rose-300 transition-colors"
          >
            <span class="flex items-center gap-2">
              <span>✕</span>
              <span>{t('editor.removeFolderFromWorkspace')}</span>
            </span>
          </button>
        {/if}

        <div class="h-px bg-neutral-800 my-1"></div>

        <button
          type="button"
          role="menuitem"
          onclick={() => handleCopyFullPath(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span>{t('editor.copyFullPath')}</span>
        </button>

        <button
          type="button"
          role="menuitem"
          onclick={() => handleCopyRelativePath(node)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span>{t('editor.copyRelativePath')}</span>
        </button>

        {#if !node.is_dir}
          <button
            type="button"
            role="menuitem"
            onclick={() => handleSendToVault(node)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-amber-500/15 hover:text-amber-400 text-amber-300 transition-colors"
          >
            <span class="flex items-center gap-2">
              <span>🔒</span>
              <span>{t('editor.sendToVault')}</span>
            </span>
          </button>

          <button
            type="button"
            role="menuitem"
            onclick={() => handleSendToHanaAi(node)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 text-cyan-300 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5 shrink-0 text-cyan-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9.75 3.104v1.896m4.5-1.896v1.896M5.25 7.5h13.5A2.25 2.25 0 0121 9.75v8.25a2.25 2.25 0 01-2.25 2.25H5.25A2.25 2.25 0 013 18.25V9.75A2.25 2.25 0 015.25 7.5zm3.75 4.5h.008v.008H9v-.008zm6 0h.008v.008H15v-.008zm-6.75 4.5h7.5" />
              </svg>
              <span>{t('editor.sendToAiChat')}</span>
            </span>
          </button>
        {/if}

        <button
          type="button"
          role="menuitem"
          onclick={() => handleRevealFile(node.path)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span>{t('editor.revealInFileManager')}</span>
        </button>
      {:else}
        <!-- Background Context Menu (Clicked on empty sidebar space) -->
        <button
          type="button"
          role="menuitem"
          onclick={() => triggerNewFile(workspacePath)}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5 text-cyan-500" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" /></svg>
            <span>{t('editor.newFile')}</span>
          </span>
          <span class="text-[10px] text-neutral-500 font-mono">+ File</span>
        </button>

        {#if !isVaultMode}
          <button
            type="button"
            role="menuitem"
            onclick={() => triggerNewFolder(workspacePath)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-amber-500/15 hover:text-amber-400 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5 text-amber-500" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 13h6m-3-3v6m-9 1V7a2 2 0 012-2h4l2 2h6a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" /></svg>
              <span>{t('editor.newFolder')}</span>
            </span>
            <span class="text-[10px] text-neutral-500 font-mono">+ Folder</span>
          </button>

          <button
            type="button"
            role="menuitem"
            disabled={!fileClipboard}
            onclick={() => handlePaste(workspacePath)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left disabled:opacity-30 disabled:pointer-events-none hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
          >
            <span class="flex items-center gap-2">
              <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2" /></svg>
              <span>{t('editor.paste')}</span>
            </span>
            <span class="text-[10px] text-neutral-500 font-mono">Ctrl+V</span>
          </button>
        {/if}

        <div class="h-px bg-neutral-800 my-1"></div>

        <button
          type="button"
          role="menuitem"
          onclick={handleRefreshWorkspace}
          class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
        >
          <span class="flex items-center gap-2">
            <svg class="w-3.5 h-3.5 text-cyan-400" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" /></svg>
            <span>{t('editor.refresh')}</span>
          </span>
        </button>

        {#if !isVaultMode}
          <button
            type="button"
            role="menuitem"
            onclick={() => handleRevealFile(workspacePath)}
            class="w-full px-3 py-1.5 flex items-center justify-between text-left hover:bg-cyan-500/15 hover:text-cyan-400 transition-colors"
          >
            <span>{t('editor.revealInFileManager')}</span>
          </button>
        {/if}
      {/if}
    </div>
  {/if}

  <!-- New File / Folder Modal -->
  {#if fileModal.open}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) fileModal.open = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-sm rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 {fileModal.type === 'folder' ? 'text-amber-400' : 'text-cyan-400'}">
          {#if fileModal.type === 'folder'}
            <svg class="w-5 h-5 shrink-0" fill="currentColor" viewBox="0 0 24 24"><path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z" /></svg>
            <h2 class="text-sm font-bold text-white tracking-wide">{t('editor.newFolderModalTitle')}</h2>
          {:else}
            <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 12h6m-6 4h6m2 5H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" /></svg>
            <h2 class="text-sm font-bold text-white tracking-wide">{t('editor.newFileModalTitle')}</h2>
          {/if}
        </div>

        <p class="text-xs text-neutral-400 mb-3 truncate">
          {fileModal.targetDir === 'vault' ? 'Secret SQLCipher Vault' : fileModal.targetDir}
        </p>

        <form
          onsubmit={(e) => {
            e.preventDefault();
            submitCreateFileOrFolder();
          }}
          class="space-y-3"
        >
          <div>
            <Input
              type="text"
              bind:value={fileModal.name}
              placeholder={t('editor.namePlaceholder')}
              class="w-full font-mono text-xs"
              autofocus
            />
          </div>

          {#if fileModal.error}
            <div class="text-[11px] text-rose-400 font-mono">
              {fileModal.error}
            </div>
          {/if}

          <div class="flex items-center justify-end gap-2 pt-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onclick={() => fileModal.open = false}
              class="text-neutral-400 hover:text-white"
            >
              {t('editor.cancelBtn')}
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              class="{fileModal.type === 'folder' ? '!bg-amber-600 hover:!bg-amber-500' : '!bg-cyan-600 hover:!bg-cyan-500'} text-white"
            >
              {t('editor.createBtn')}
            </Button>
          </div>
        </form>
      </div>
    </div>
  {/if}

  <!-- Formation Modal (Updated with Custom Builder Button) -->
  {#if showFormationModal}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) showFormationModal = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-lg rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center justify-between gap-2 mb-1">
          <div class="flex items-center gap-2 text-purple-400">
            <span class="text-lg">🏗️</span>
            <h2 class="text-sm font-bold text-white tracking-wide">{t('editor.formationModalTitle')}</h2>
          </div>
          <Button
            type="button"
            variant="primary"
            size="sm"
            onclick={() => {
              showFormationModal = false;
              showCreateTemplateModal = true;
            }}
            class="!bg-purple-600 hover:!bg-purple-500 text-white text-xs flex items-center gap-1"
          >
            <span>⭐</span>
            <span>+ {t('editor.createCustomTemplate')}</span>
          </Button>
        </div>
        <p class="text-xs text-neutral-400 mb-4">
          {t('editor.formationModalDesc')} <span class="font-mono text-cyan-400">{workspacePath || 'Root Workspace'}</span>
        </p>

        <div class="space-y-3 max-h-80 overflow-y-auto pr-1">
          {#each [...baseFormations, ...customTemplates] as fmt (fmt.id)}
            <div class="p-3.5 rounded-xl border border-neutral-800 bg-neutral-950/70 hover:border-purple-500/50 transition-all flex flex-col gap-2">
              <div class="flex items-start justify-between gap-2">
                <div>
                  <h3 class="text-xs font-bold text-white flex items-center gap-1.5">
                    <span>📁</span>
                    <span>{fmt.title}</span>
                    {#if ('isCustom' in fmt && fmt.isCustom) || fmt.id.startsWith('tmpl_')}
                      <span class="text-[9px] px-1.5 py-0.2 rounded bg-amber-500/20 text-amber-300 font-bold border border-amber-500/30">CUSTOM</span>
                    {/if}
                  </h3>
                  <p class="text-[11px] text-neutral-400 mt-0.5">{fmt.description}</p>
                </div>
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  class="!bg-purple-600 hover:!bg-purple-500 text-white shrink-0 text-xs"
                  onclick={() => applyFolderFormation(fmt)}
                >
                  {t('editor.applyFormation')}
                </Button>
              </div>

              <!-- Badges of folders to be created -->
              <div class="flex flex-wrap gap-1.5 pt-1 border-t border-neutral-800/80">
                {#each fmt.folders as f}
                  <span class="px-2 py-0.5 rounded text-[10px] font-mono bg-neutral-800/80 text-neutral-300 border border-neutral-700/50">
                    📂 {f}
                  </span>
                {/each}
              </div>
            </div>
          {/each}
        </div>

        <div class="flex items-center justify-end gap-2 pt-4 border-t border-neutral-800 mt-4">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onclick={() => (showFormationModal = false)}
            class="text-neutral-400 hover:text-white"
          >
            {t('editor.closeModal')}
          </Button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Save Workspace Modal -->
  {#if showSaveWorkspaceModal}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) showSaveWorkspaceModal = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-sm rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 text-cyan-400">
          <span class="text-lg">💾</span>
          <h2 class="text-sm font-bold text-white tracking-wide">{t('editor.saveWorkspace')}</h2>
        </div>
        <p class="text-xs text-neutral-400 mb-3">
          {t('editor.saveWorkspaceHint', { count: multiRootFolders.length })}
        </p>

        <form
          onsubmit={(e) => {
            e.preventDefault();
            saveCurrentWorkspaceAs(workspaceModalName);
          }}
          class="space-y-3"
        >
          <div>
            <label for="ws_name" class="block text-[11px] text-neutral-400 mb-1">{t('editor.workspaceNamePrompt')}</label>
            <Input
              id="ws_name"
              type="text"
              bind:value={workspaceModalName}
              placeholder={t('editor.exampleWorkspaceName')}
              class="w-full font-sans text-xs"
              autofocus
            />
          </div>

          <div class="flex items-center justify-end gap-2 pt-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onclick={() => (showSaveWorkspaceModal = false)}
              class="text-neutral-400 hover:text-white"
            >
              {t('editor.closeModal')}
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              class="!bg-cyan-600 hover:!bg-cyan-500 text-white"
            >
              {t('editor.saveWorkspace')}
            </Button>
          </div>
        </form>
      </div>
    </div>
  {/if}

  <!-- Manage Workspaces Modal -->
  {#if showWorkspaceManagerModal}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) showWorkspaceManagerModal = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-lg rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center justify-between gap-2 mb-2">
          <div class="flex items-center gap-2 text-cyan-400">
            <span class="text-lg">⚙️</span>
            <h2 class="text-sm font-bold text-white tracking-wide">{t('editor.manageWorkspaces')}</h2>
          </div>
          <Button
            type="button"
            variant="primary"
            size="sm"
            onclick={() => {
              showWorkspaceManagerModal = false;
              createNewEmptyWorkspace();
            }}
            class="!bg-cyan-600 hover:!bg-cyan-500 text-white text-xs"
          >
            + {t('editor.newWorkspace')}
          </Button>
        </div>

        <p class="text-xs text-neutral-400 mb-4">
          {t('editor.manageWorkspacesHint')}
        </p>

        <div class="space-y-2 max-h-72 overflow-y-auto pr-1">
          {#if customWorkspaces.length === 0}
            <div class="p-6 text-center text-neutral-500 italic text-xs bg-neutral-950/50 rounded-xl border border-neutral-800">
              {t('ui.page.noWorkspacesNotice')}
            </div>
          {:else}
            {#each customWorkspaces as ws (ws.id)}
              <div class="p-3 rounded-xl border {activeWorkspace?.id === ws.id ? 'border-cyan-500/60 bg-cyan-950/20' : 'border-neutral-800 bg-neutral-950/60'} flex items-start justify-between gap-3">
                <div class="flex-1 min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="text-base">📁</span>
                    <span class="font-bold text-xs text-white truncate">{ws.name}</span>
                    {#if activeWorkspace?.id === ws.id}
                      <span class="text-[9px] px-1.5 py-0.2 rounded bg-cyan-500/20 text-cyan-400 font-bold border border-cyan-500/30">AKTIF</span>
                    {/if}
                  </div>
                  <div class="text-[11px] text-neutral-400 mt-1 font-mono">
                    {ws.folders.length} {t('editor.projectFolders')}
                  </div>
                  <div class="flex flex-wrap gap-1 mt-1">
                    {#each ws.folders as f}
                      <span class="px-1.5 py-0.5 rounded text-[10px] font-mono bg-neutral-800 text-neutral-300 truncate max-w-[200px]" title={f}>
                        {f.split('/').pop()}
                      </span>
                    {/each}
                    {#if ws.folders.length === 0}
                      <span class="text-[10px] text-neutral-500 italic">{t('ui.page.workspaceEmpty')}</span>
                    {/if}
                  </div>
                </div>

                <div class="flex items-center gap-1.5 shrink-0">
                  {#if activeWorkspace?.id !== ws.id}
                    <Button
                      type="button"
                      variant="primary"
                      size="sm"
                      class="!bg-neutral-800 hover:!bg-neutral-700 text-white text-xs"
                      onclick={() => {
                        openCustomWorkspace(ws);
                        showWorkspaceManagerModal = false;
                      }}
                    >
                      Buka
                    </Button>
                  {/if}
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    class="text-rose-400 hover:text-rose-300 hover:bg-rose-500/10 text-xs"
                    onclick={() => deleteCustomWorkspace(ws.id)}
                  >
                    {t('common.delete')}
                  </Button>
                </div>
              </div>
            {/each}
          {/if}
        </div>

        <div class="flex items-center justify-end gap-2 pt-4 border-t border-neutral-800 mt-4">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onclick={() => (showWorkspaceManagerModal = false)}
            class="text-neutral-400 hover:text-white"
          >
            {t('editor.closeModal')}
          </Button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Create Custom Template Modal (Pro Exclusive) -->
  {#if showCreateTemplateModal}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) showCreateTemplateModal = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-md rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 text-purple-400">
          <span class="text-lg">⭐</span>
          <h2 class="text-sm font-bold text-white tracking-wide">{t('editor.customTemplatesPro')}</h2>
          <span class="text-[9px] px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-300 font-bold border border-amber-500/30">PRO</span>
        </div>

        {#if !pro.isPro}
          <div class="p-3 bg-amber-500/10 border border-amber-500/30 rounded-xl text-amber-300 text-xs mb-3">
            {t('editor.proExclusiveNotice')}
          </div>
        {/if}

        <form
          onsubmit={(e) => {
            e.preventDefault();
            saveNewCustomTemplate();
          }}
          class="space-y-3"
        >
          <div>
            <label for="tmpl_title" class="block text-[11px] text-neutral-400 mb-1">{t('editor.templateNamePrompt')}</label>
            <Input
              id="tmpl_title"
              type="text"
              bind:value={newTemplateTitle}
              placeholder={t('a11y.templateNameExample')}
              class="w-full font-sans text-xs"
              disabled={!pro.isPro}
              autofocus
            />
          </div>

          <div>
            <label for="tmpl_desc" class="block text-[11px] text-neutral-400 mb-1">{t('editor.templateDescPrompt')}</label>
            <Input
              id="tmpl_desc"
              type="text"
              bind:value={newTemplateDesc}
              placeholder={t('a11y.templateDescExample')}
              class="w-full font-sans text-xs"
              disabled={!pro.isPro}
            />
          </div>

          <div>
            <label for="tmpl_folders" class="block text-[11px] text-neutral-400 mb-1">{t('editor.templateFoldersPrompt')}</label>
            <textarea
              id="tmpl_folders"
              bind:value={newTemplateFoldersText}
              rows="5"
              placeholder={t('a11y.templateFoldersExample')}
              class="w-full p-2.5 rounded-xl border border-neutral-700 bg-neutral-950 font-mono text-xs text-neutral-200 focus:outline-none focus:border-purple-500"
              disabled={!pro.isPro}
            ></textarea>
          </div>

          <div class="flex items-center justify-end gap-2 pt-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onclick={() => (showCreateTemplateModal = false)}
              class="text-neutral-400 hover:text-white"
            >
              {t('editor.closeModal')}
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              class="!bg-purple-600 hover:!bg-purple-500 text-white disabled:opacity-40"
              disabled={!pro.isPro}
            >
              Simpan Template
            </Button>
          </div>
        </form>
      </div>
    </div>
  {/if}

  <!-- Conflict Resolution Modal (R-02) -->
  {#if conflictModal.open}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) conflictModal.open = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-md rounded-2xl bg-neutral-900 border border-amber-500/50 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 text-amber-400">
          <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z" />
          </svg>
          <h2 class="text-sm font-bold text-white tracking-wide">
            {t('editor.conflictModalTitle')}
          </h2>
        </div>

        <p class="text-xs text-neutral-300 mb-3 leading-relaxed">
          {t('editor.conflictModalDesc', { name: conflictModal.fileName })}
        </p>

        <div class="p-2.5 rounded-lg bg-neutral-950/80 border border-neutral-800 text-[11px] font-mono text-neutral-400 mb-4 truncate">
          {conflictModal.filePath}
        </div>

        <div class="flex flex-col gap-2">
          <Button
            type="button"
            variant="primary"
            size="sm"
            onclick={resolveConflictKeepMine}
            class="!bg-amber-600 hover:!bg-amber-500 text-white w-full justify-center"
          >
            {t('editor.conflictKeepMine')}
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="sm"
            onclick={resolveConflictTakeTheirs}
            class="text-neutral-300 hover:text-white border border-neutral-700 bg-neutral-800/60 hover:bg-neutral-800 w-full justify-center"
          >
            {t('editor.conflictTakeTheirs')}
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="sm"
            onclick={resolveConflictSaveCopy}
            class="text-neutral-300 hover:text-white border border-neutral-700 bg-neutral-800/60 hover:bg-neutral-800 w-full justify-center"
          >
            {t('editor.conflictSaveCopy')}
          </Button>
        </div>

        <div class="flex justify-end pt-3">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onclick={() => (conflictModal.open = false)}
            class="text-neutral-400 hover:text-white"
          >
            {t('editor.cancelBtn')}
          </Button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Rename Modal -->
  {#if renameModal.open && renameModal.node}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) renameModal.open = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-sm rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 text-cyan-400">
          <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z" /></svg>
          <h2 class="text-sm font-bold text-white tracking-wide">
            {t('editor.renameModalTitle', { type: renameModal.node.is_dir ? 'Folder' : 'File' })}
          </h2>
        </div>

        <p class="text-xs text-neutral-400 mb-3 truncate">
          {renameModal.node.path}
        </p>

        <form
          onsubmit={(e) => {
            e.preventDefault();
            submitRename();
          }}
          class="space-y-3"
        >
          <div>
            <label for="rename-input" class="block text-[11px] text-neutral-400 mb-1">{t('editor.newNameLabel')}</label>
            <Input
              id="rename-input"
              type="text"
              bind:value={renameModal.name}
              placeholder={t('editor.namePlaceholder')}
              class="w-full font-mono text-xs"
              autofocus
            />
          </div>

          {#if renameModal.error}
            <div class="text-[11px] text-rose-400 font-mono">
              {renameModal.error}
            </div>
          {/if}

          <div class="flex items-center justify-end gap-2 pt-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onclick={() => renameModal.open = false}
              class="text-neutral-400 hover:text-white"
            >
              {t('editor.cancelBtn')}
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              class="!bg-cyan-600 hover:!bg-cyan-500 text-white"
            >
              {t('editor.renameBtn')}
            </Button>
          </div>
        </form>
      </div>
    </div>
  {/if}

  <!-- Delete Confirmation Modal -->
  {#if deleteModal.open && deleteModal.node}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget && !deleteModal.loading) deleteModal.open = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        class="w-full max-w-sm rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 text-rose-400">
          <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" /></svg>
          <h2 class="text-sm font-bold text-white tracking-wide">
            {t('editor.deleteModalTitle', { type: deleteModal.node.is_dir ? 'Folder' : 'File' })}
          </h2>
        </div>

        <p class="text-xs text-neutral-300 mb-2 leading-relaxed">
          {t('editor.deleteModalDesc', { name: deleteModal.node.name })}
        </p>

        <div class="p-2.5 rounded-lg bg-neutral-950/80 border border-neutral-800 text-[11px] font-mono text-neutral-400 mb-4 truncate">
          {deleteModal.node.path}
        </div>

        <div class="flex items-center justify-end gap-2">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={deleteModal.loading}
            onclick={() => deleteModal.open = false}
            class="text-neutral-400 hover:text-white"
          >
            {t('editor.cancelBtn')}
          </Button>
          <Button
            type="button"
            variant="danger"
            size="sm"
            disabled={deleteModal.loading}
            loading={deleteModal.loading}
            onclick={submitDelete}
            class="!bg-rose-600 hover:!bg-rose-500 text-white"
          >
            {t('editor.deleteBtn')}
          </Button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Secret Vault Setup / Unlock Password Modal -->
  {#if vaultModalOpen}
    <div
      role="presentation"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-xs p-4 select-none animate-in fade-in duration-100"
      onclick={(e) => {
        if (e.target === e.currentTarget) closeVaultModal();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="vault-modal-title"
        class="w-full max-w-sm rounded-2xl bg-neutral-900 border border-neutral-700/80 p-5 shadow-2xl shadow-black text-neutral-200"
      >
        <div class="flex items-center gap-2 mb-2 text-amber-400">
          <svg class="w-5 h-5 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4h8z" />
          </svg>
          <h2 id="vault-modal-title" class="text-sm font-bold text-white tracking-wide">
            {isVaultSetup ? t('editor.setupVaultTitle') : t('editor.unlockVaultTitle')}
          </h2>
        </div>

        <p class="text-xs text-neutral-400 mb-4 leading-relaxed">
          {isVaultSetup ? t('editor.setupVaultDesc') : t('editor.unlockVaultDesc')}
        </p>

        <form
          onsubmit={(e) => {
            e.preventDefault();
            handleVaultPasswordSubmit();
          }}
          class="space-y-3"
        >
          <div>
            <Input
              type="password"
              bind:value={vaultPassword}
              placeholder={t('editor.masterPasswordPlaceholder')}
              class="w-full font-mono text-xs"
            />
          </div>

          {#if isVaultSetup}
            <div>
              <Input
                type="password"
                bind:value={vaultConfirmPassword}
                placeholder={t('editor.confirmPasswordPlaceholder')}
                class="w-full font-mono text-xs"
              />
            </div>
          {/if}

          {#if vaultPasswordError}
            <div class="text-[11px] text-rose-400 font-mono">
              {vaultPasswordError}
            </div>
          {/if}

          <div class="flex items-center justify-end gap-2 pt-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onclick={closeVaultModal}
              class="text-neutral-400 hover:text-white"
            >
              {t('editor.cancelBtn')}
            </Button>
            <Button
              type="submit"
              variant="warning"
              size="sm"
              disabled={isVaultModalLoading || !vaultPassword.trim()}
              loading={isVaultModalLoading}
              class="bg-amber-500 hover:bg-amber-400 text-neutral-950 font-semibold"
            >
              {isVaultSetup ? t('editor.setupVaultBtn') : t('editor.unlockVaultBtn')}
            </Button>
          </div>
        </form>
      </div>
    </div>
  {/if}
</div>

<style>
  :global(.cm-editor) {
    height: 100% !important;
    max-height: 100% !important;
    background-color: transparent !important;
    font-size: 13px !important;
  }
  :global(.cm-editor.cm-focused) {
    outline: none !important;
  }
  :global(.cm-scroller) {
    height: 100% !important;
    max-height: 100% !important;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace !important;
    line-height: 1.65 !important;
    overflow: auto !important;
  }
  :global(.cm-gutters) {
    background-color: transparent !important;
    border-right: 1px solid rgba(255, 255, 255, 0.08) !important;
    color: #71717a !important;
  }
  :global(.dark .cm-gutters) {
    border-right-color: rgba(255, 255, 255, 0.08) !important;
    color: #71717a !important;
  }
  :global(:not(.dark) .cm-gutters) {
    border-right-color: rgba(0, 0, 0, 0.08) !important;
    color: #a1a1aa !important;
  }
  :global(.cm-lineNumbers .cm-gutterElement) {
    padding: 0 10px 0 6px !important;
    min-width: 28px !important;
    text-align: right !important;
    line-height: 1.65 !important;
  }
  :global(.cm-foldGutter .cm-gutterElement) {
    padding: 0 4px !important;
    line-height: 1.65 !important;
  }
  :global(.cm-content) {
    padding: 8px 14px !important;
    line-height: 1.65 !important;
  }
  :global(.cm-line) {
    line-height: 1.65 !important;
  }

  /* Live Smart WYSIWYG Mode Canvas: 100% Matches Preview Typography */
  :global(.cm-live-mode) {
    font-size: 0.95rem !important;
    background: transparent !important;
  }
  :global(.cm-live-mode .cm-editor) {
    background: transparent !important;
    background-color: transparent !important;
  }
  :global(.cm-live-mode .cm-gutters) {
    display: none !important;
    width: 0 !important;
    border: none !important;
    background: transparent !important;
  }
  :global(.cm-live-mode .cm-activeLine) {
    background: transparent !important;
    background-color: transparent !important;
  }
  :global(.cm-live-mode .cm-scroller) {
    height: 100% !important;
    max-height: 100% !important;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif !important;
    font-size: 0.95rem !important;
    line-height: 1.75 !important;
    overflow: auto !important;
    background: transparent !important;
  }
  :global(.cm-live-mode .cm-content) {
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif !important;
    font-size: 0.95rem !important;
    line-height: 1.75 !important;
    padding: 2.5rem 2.5rem 8rem 2.5rem !important;
    max-width: 54rem !important;
    margin: 0 auto !important;
    background: transparent !important;
  }
  :global(html.dark .cm-live-mode .cm-content) {
    color: #d4d4d8 !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-content) {
    color: #18181b !important;
  }
  :global(.cm-live-mode .cm-line) {
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif !important;
    line-height: 1.75 !important;
    padding: 2px 0 !important;
  }

  /* Live Smart Markdown Tokens (Smooth inline hiding and reveal on line cursor) */
  :global(.cm-live-token-hidden) {
    display: inline-block !important;
    width: 0 !important;
    max-width: 0 !important;
    font-size: 0 !important;
    opacity: 0 !important;
    overflow: hidden !important;
    vertical-align: middle !important;
    user-select: none !important;
  }
  :global(.cm-live-token-active) {
    opacity: 0.45 !important;
    font-size: 0.85em !important;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace !important;
    color: #06b6d4 !important;
  }

  /* Scalable Vector SVG Graphic Canvas Preview */
  :global(.svg-graphic-wrapper svg) {
    max-width: 100% !important;
    max-height: 480px !important;
    width: auto !important;
    height: auto !important;
    display: block !important;
  }

  /* Live Smart Headings (Identical to Preview H1, H2, H3, H4) */
  :global(.cm-live-mode .cm-live-h1) {
    font-size: 1.85rem !important;
    font-weight: 700 !important;
    line-height: 1.3 !important;
    letter-spacing: -0.02em !important;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08) !important;
    padding-bottom: 0.5rem !important;
    padding-top: 1.25rem !important;
  }
  :global(html.dark .cm-live-mode .cm-live-h1) {
    color: #fafafa !important;
    border-bottom-color: rgba(255, 255, 255, 0.08) !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-h1) {
    color: #09090b !important;
    border-bottom-color: rgba(0, 0, 0, 0.08) !important;
  }

  :global(.cm-live-mode .cm-live-h2) {
    font-size: 1.45rem !important;
    font-weight: 700 !important;
    line-height: 1.3 !important;
    letter-spacing: -0.02em !important;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05) !important;
    padding-bottom: 0.35rem !important;
    padding-top: 1rem !important;
  }
  :global(html.dark .cm-live-mode .cm-live-h2) {
    color: #fafafa !important;
    border-bottom-color: rgba(255, 255, 255, 0.05) !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-h2) {
    color: #09090b !important;
    border-bottom-color: rgba(0, 0, 0, 0.05) !important;
  }

  :global(.cm-live-mode .cm-live-h3) {
    font-size: 1.25rem !important;
    font-weight: 700 !important;
    line-height: 1.3 !important;
    letter-spacing: -0.02em !important;
    padding-top: 0.75rem !important;
  }
  :global(html.dark .cm-live-mode .cm-live-h3) {
    color: #fafafa !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-h3) {
    color: #09090b !important;
  }

  :global(.cm-live-mode .cm-live-h4) {
    font-size: 1.05rem !important;
    font-weight: 700 !important;
    letter-spacing: -0.02em !important;
    padding-top: 0.5rem !important;
  }

  /* Bold, Italic, Code, Blockquote: Identical to Preview */
  :global(.cm-live-mode .cm-live-bold) {
    font-weight: 600 !important;
  }
  :global(html.dark .cm-live-mode .cm-live-bold) {
    color: #fafafa !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-bold) {
    color: #09090b !important;
  }

  :global(.cm-live-mode .cm-live-italic) {
    font-style: italic !important;
  }
  :global(html.dark .cm-live-mode .cm-live-italic) {
    color: #f4f4f5 !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-italic) {
    color: #27272a !important;
  }

  :global(.cm-live-mode .cm-live-inlinecode) {
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace !important;
    font-size: 0.85em !important;
    border-radius: 4px !important;
    padding: 0.15rem 0.35rem !important;
  }
  :global(html.dark .cm-live-mode .cm-live-inlinecode) {
    background-color: rgba(255, 255, 255, 0.08) !important;
    color: #22d3ee !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-inlinecode) {
    background-color: #f4f4f5 !important;
    color: #0891b2 !important;
  }

  :global(.cm-live-mode .cm-live-strike) {
    text-decoration: line-through !important;
    opacity: 0.65 !important;
  }

  :global(.cm-live-mode .cm-live-quote) {
    border-left: 4px solid #06b6d4 !important;
    padding-left: 1rem !important;
    border-radius: 0 6px 6px 0 !important;
    font-style: italic !important;
  }
  :global(html.dark .cm-live-mode .cm-live-quote) {
    background: rgba(6, 182, 212, 0.06) !important;
    color: #a1a1aa !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-quote) {
    background: rgba(6, 182, 212, 0.03) !important;
    color: #52525b !important;
  }

  :global(.cm-live-mode .cm-live-listmark) {
    color: #06b6d4 !important;
    font-weight: 700 !important;
    margin-right: 0.25rem !important;
  }

  :global(.cm-live-mode .cm-live-list-item) {
    padding-left: 1.5rem !important;
    text-indent: -1.25rem !important;
  }
  :global(.cm-live-mode .cm-live-list-item-indent-1) {
    padding-left: 2.75rem !important;
    text-indent: -1.25rem !important;
  }
  :global(.cm-live-mode .cm-live-list-item-indent-2) {
    padding-left: 4rem !important;
    text-indent: -1.25rem !important;
  }

  :global(.cm-live-mode .cm-live-bullet) {
    font-size: 0 !important;
    color: transparent !important;
    display: inline-block !important;
    width: 1.25rem !important;
    vertical-align: middle !important;
    user-select: none !important;
  }
  :global(.cm-live-mode .cm-live-bullet::before) {
    content: "•" !important;
    font-size: 1.25rem !important;
    color: #06b6d4 !important;
    font-weight: 700 !important;
    display: inline-block !important;
    line-height: 1 !important;
  }

  :global(.cm-live-mode .cm-live-ascii) {
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace !important;
    font-size: 0.88em !important;
    line-height: 1.25 !important;
    letter-spacing: 0 !important;
    white-space: pre !important;
  }

  :global(.cm-live-mode .cm-live-link) {
    color: #22d3ee !important;
    text-decoration: underline !important;
    text-underline-offset: 3px !important;
    cursor: pointer !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-link) {
    color: #0891b2 !important;
  }

  :global(.cm-live-mode .cm-live-codeblock) {
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace !important;
    font-size: 0.88em !important;
    padding-left: 1rem !important;
    padding-right: 1rem !important;
  }
  :global(html.dark .cm-live-mode .cm-live-codeblock) {
    background: rgba(0, 0, 0, 0.35) !important;
    color: #93c5fd !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-codeblock) {
    background: #f1f5f9 !important;
    color: #1e293b !important;
  }

  :global(.cm-live-mode .cm-live-hr) {
    border-top: 1px solid rgba(255, 255, 255, 0.12) !important;
    padding-top: 0.75rem !important;
    margin-top: 0.75rem !important;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-hr) {
    border-top-color: rgba(0, 0, 0, 0.1) !important;
  }

  /* Live Smart GFM tables: read-only block widget, scrolls horizontally when
     the table is wider than the editor column. */
  :global(.cm-live-mode .cm-live-table) {
    margin: 1.25rem 0;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 0.65rem;
    overflow-x: auto;
    background: rgba(255, 255, 255, 0.01);
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-table) {
    border-color: #e2e8f0;
    background: #ffffff;
  }
  :global(.cm-live-mode .cm-live-table table) {
    width: 100%;
    min-width: 420px;
    border-collapse: collapse;
    font-size: 0.88rem;
    text-align: left;
  }
  :global(.cm-live-mode .cm-live-table th) {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 0.6rem 1rem;
    font-weight: 600;
    font-size: 0.75rem;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    vertical-align: top;
    overflow-wrap: anywhere;
    background: rgba(6, 182, 212, 0.08);
    color: #22d3ee;
    border-bottom: 1px solid rgba(255, 255, 255, 0.1);
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-table th) {
    background: #ecfeff;
    color: #0891b2;
    border-bottom-color: #cffafe;
  }
  :global(.cm-live-mode .cm-live-table td) {
    padding: 0.6rem 1rem;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    vertical-align: top;
    overflow-wrap: anywhere;
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-table td) {
    border-bottom-color: #f1f5f9;
  }
  :global(.cm-live-mode .cm-live-table tr:nth-child(even) td) {
    background: rgba(255, 255, 255, 0.02);
  }
  :global(html:not(.dark) .cm-live-mode .cm-live-table tr:nth-child(even) td) {
    background: #f8fafc;
  }
  :global(.cm-live-mode .cm-live-table tr:last-child td) {
    border-bottom: none;
  }
  :global(.cm-live-mode .cm-live-table-fallback) {
    margin: 0;
    padding: 0.75rem 1rem;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace !important;
    font-size: 0.85em !important;
    white-space: pre-wrap;
  }

  /* ---- Stage A: callouts, footnotes, wikilinks, frontmatter, syntax tokens ---- */
  :global(.callout) { margin: 1rem 0; padding: 0.75rem 1rem; border-left: 4px solid #06b6d4; border-radius: 0.5rem; background: rgba(6, 182, 212, 0.08); }
  :global(.callout-title) { font-weight: 600; margin-bottom: 0.25rem; }
  :global(.callout-body > :first-child) { margin-top: 0; }
  :global(.callout-body > :last-child) { margin-bottom: 0; }
  :global(.callout-warning), :global(.callout-caution) { border-left-color: #f59e0b; background: rgba(245, 158, 11, 0.1); }
  :global(.callout-danger), :global(.callout-failure), :global(.callout-bug) { border-left-color: #ef4444; background: rgba(239, 68, 68, 0.1); }
  :global(.callout-success), :global(.callout-tip) { border-left-color: #10b981; background: rgba(16, 185, 129, 0.1); }
  :global(.callout-important) { border-left-color: #a855f7; background: rgba(168, 85, 247, 0.1); }
  :global(.footnotes) { font-size: 0.875em; opacity: 0.9; margin-top: 2rem; }
  :global(.footnote-ref) { font-size: 0.75em; }
  :global(.footnote-back) { text-decoration: none; margin-left: 0.25rem; }
  :global(a.wikilink) { color: #22d3ee; text-decoration: none; border-bottom: 1px dashed currentColor; cursor: pointer; }
  :global(.frontmatter-block) { margin-bottom: 1rem; font-size: 0.8rem; opacity: 0.85; }
  :global(.frontmatter-block summary) { cursor: pointer; }
  :global(.katex-block) { overflow-x: auto; }
  :global(.tok-keyword), :global(.tok-controlKeyword), :global(.tok-operatorKeyword), :global(.tok-definitionKeyword), :global(.tok-moduleKeyword) { color: #c084fc; }
  :global(.tok-string), :global(.tok-string2), :global(.tok-regexp) { color: #86efac; }
  :global(.tok-number), :global(.tok-bool), :global(.tok-null), :global(.tok-atom) { color: #fbbf24; }
  :global(.tok-comment), :global(.tok-lineComment), :global(.tok-blockComment) { color: #71717a; font-style: italic; }
  :global(.tok-typeName), :global(.tok-className), :global(.tok-namespace) { color: #67e8f9; }
  :global(.tok-propertyName), :global(.tok-variableName), :global(.tok-labelName) { color: #93c5fd; }
  :global(.tok-function) { color: #60a5fa; }
  :global(.tok-meta), :global(.tok-punctuation) { color: #a1a1aa; }

  /* ---- Stage B: embeds, lightbox cursor ---- */
  :global(.note-embed-filled) { display: block; margin: 1rem 0; padding: 0.5rem 1rem; border-left: 3px solid #22d3ee; border-radius: 0.375rem; background: rgba(34, 211, 238, 0.05); }
  :global(.note-embed-title) { font-size: 0.75rem; margin-bottom: 0.25rem; opacity: 0.8; }
  :global(.markdown-preview img), :global(.prose img) { cursor: zoom-in; }
</style>
