// Global multi-document tab state for CAMark Markdown Studio.
// Preserves open docs, active tab, and per-tab viewMode across route changes & session.

import { baseName, toAppPath } from '$lib/utils/paths';

export interface DocTab {
  id: string; // unique key: filepath or `vault://id`
  path: string; // filesystem path OR `vault://id`
  title: string;
  isVault: boolean;
  isDirty: boolean;
  versionStamp?: string;
  changedOnDisk?: boolean;
}

interface StoredTab {
  id: string;
  path: string;
  title: string;
  isVault: boolean;
}

/** Older versions stored Windows paths with `\`, sometimes the same file in two spellings. */
export function readStoredTabs(raw: string): DocTab[] {
  const byId = new Map<string, DocTab>();
  for (const tab of JSON.parse(raw) as StoredTab[]) {
    const id = toAppPath(tab.id);
    if (byId.has(id)) continue;
    // The old code took the whole path for the name.
    const title = tab.isVault ? tab.title : baseName(toAppPath(tab.title));
    byId.set(id, { ...tab, id, path: toAppPath(tab.path), title, isDirty: false });
  }
  return [...byId.values()];
}

function readStoredActiveId(): string | null {
  const id = localStorage.getItem(ACTIVE_TAB_KEY);
  return id === null ? null : toAppPath(id);
}

export type ViewMode = 'editor' | 'live' | 'split' | 'preview';

const STORAGE_KEY = 'camark_open_tabs_v1';
const ACTIVE_TAB_KEY = 'camark_active_tab_v1';
const VIEW_MODE_KEY = 'camark_view_mode_v1';

function getInitialViewMode(): ViewMode {
  if (typeof localStorage === 'undefined') return 'split';
  try {
    const vm = localStorage.getItem(VIEW_MODE_KEY);
    if (vm === 'editor' || vm === 'live' || vm === 'split' || vm === 'preview') return vm;
  } catch {}
  return 'split';
}

function getInitialTabs(): { tabs: DocTab[]; activeTabId: string | null } {
  if (typeof localStorage === 'undefined') return { tabs: [], activeTabId: null };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    const activeRaw = readStoredActiveId();
    if (raw) {
      const t = readStoredTabs(raw);
      const a = activeRaw && t.some((tab) => tab.id === activeRaw) ? activeRaw : (t[0]?.id ?? null);
      return { tabs: t, activeTabId: a };
    }
  } catch {}
  return { tabs: [], activeTabId: null };
}

const initialSession = getInitialTabs();
let tabs = $state<DocTab[]>(initialSession.tabs);
let activeTabId = $state<string | null>(initialSession.activeTabId);
let viewMode = $state<ViewMode>(getInitialViewMode());

function persist() {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(tabs.map((t) => ({ id: t.id, path: t.path, title: t.title, isVault: t.isVault }))));
    if (activeTabId) localStorage.setItem(ACTIVE_TAB_KEY, activeTabId);
    localStorage.setItem(VIEW_MODE_KEY, viewMode);
  } catch {
    /* ignore quota */
  }
}

export function getDocTabs() {
  return tabs;
}

export function getActiveTabId() {
  return activeTabId;
}

export function getActiveTab(): DocTab | null {
  return tabs.find((t) => t.id === activeTabId) ?? null;
}

export function getViewMode() {
  return viewMode;
}

export function restoreTabs() {
  if (typeof localStorage === 'undefined') return;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    const activeRaw = readStoredActiveId();
    const vm = localStorage.getItem(VIEW_MODE_KEY);
    if (raw) {
      tabs = readStoredTabs(raw);
    }
    activeTabId = activeRaw && tabs.some((t) => t.id === activeRaw) ? activeRaw : (tabs[0]?.id ?? null);
    if (vm === 'editor' || vm === 'live' || vm === 'split' || vm === 'preview') {
      viewMode = vm;
    } else {
      viewMode = 'split';
    }
  } catch {
    tabs = [];
    activeTabId = null;
    viewMode = 'split';
  }
}

export function openTab(path: string, title: string, isVault = false): void {
  const id = path;
  const existing = tabs.find((t) => t.id === id);
  if (existing) {
    existing.title = title;
    existing.isVault = isVault;
    activeTabId = id;
    persist();
    return;
  }
  const newTab: DocTab = { id, path, title, isVault, isDirty: false };
  tabs = [...tabs, newTab];
  activeTabId = id;
  persist();
}

export function closeTab(id: string): void {
  const idx = tabs.findIndex((t) => t.id === id);
  if (idx === -1) return;
  tabs = tabs.filter((t) => t.id !== id);
  if (activeTabId === id) {
    const next = tabs[Math.min(idx, tabs.length - 1)];
    activeTabId = next ? next.id : null;
  }
  persist();
}

export function closeOtherTabs(id: string): void {
  const target = tabs.find((t) => t.id === id);
  if (!target) return;
  tabs = [target];
  activeTabId = id;
  persist();
}

export function closeTabsToRight(id: string): void {
  const idx = tabs.findIndex((t) => t.id === id);
  if (idx === -1) return;
  tabs = tabs.slice(0, idx + 1);
  if (!tabs.some((t) => t.id === activeTabId)) {
    activeTabId = id;
  }
  persist();
}

export function closeAllTabs(): void {
  tabs = [];
  activeTabId = null;
  persist();
}

/**
 * Moves `fromId` next to `toId` (after it when `after` is true, before it otherwise).
 * Returns the same array instance when nothing would change, so callers can skip a write.
 */
export function reorderTabs<T extends { id: string }>(
  list: readonly T[],
  fromId: string,
  toId: string,
  after: boolean
): readonly T[] {
  if (fromId === toId) return list;
  const from = list.findIndex((t) => t.id === fromId);
  const to = list.findIndex((t) => t.id === toId);
  if (from === -1 || to === -1) return list;
  const moving = list[from];
  if (!moving) return list;
  const rest = list.filter((t) => t.id !== fromId);
  const target = rest.findIndex((t) => t.id === toId);
  const insertAt = after ? target + 1 : target;
  if (insertAt === from) return list;
  return [...rest.slice(0, insertAt), moving, ...rest.slice(insertAt)];
}

/** Drag-and-drop reorder of open tabs. The active tab and unsaved state are kept. */
export function moveTab(fromId: string, toId: string, after: boolean): void {
  const next = reorderTabs(tabs, fromId, toId, after);
  if (next === tabs) return;
  tabs = [...next];
  persist();
}

export function setActiveTab(id: string): void {
  activeTabId = id;
  persist();
}

export function setDirty(id: string, dirty: boolean): void {
  const tab = tabs.find((t) => t.id === id);
  if (tab && tab.isDirty !== dirty) {
    tab.isDirty = dirty;
    tabs = [...tabs]; // trigger reactivity
    persist();
  }
}

export function setTabVersionStamp(id: string, stamp: string): void {
  const tab = tabs.find((t) => t.id === id);
  if (tab) {
    tab.versionStamp = stamp;
  }
}

export function getTabVersionStamp(id: string): string | undefined {
  return tabs.find((t) => t.id === id)?.versionStamp;
}

export function setTabChangedOnDisk(id: string, changed: boolean): void {
  const tab = tabs.find((t) => t.id === id);
  if (tab && tab.changedOnDisk !== changed) {
    tab.changedOnDisk = changed;
    tabs = [...tabs];
  }
}

export function getTabChangedOnDisk(id: string): boolean {
  return !!tabs.find((t) => t.id === id)?.changedOnDisk;
}

export function setViewMode(mode: ViewMode): void {
  viewMode = mode;
  persist();
}

let isSavingDoc = $state<boolean>(false);

export function getIsSavingDoc(): boolean {
  return isSavingDoc;
}

export function setIsSavingDoc(saving: boolean): void {
  isSavingDoc = saving;
}

export type ExporterType = 'pdf' | 'html';
export type ExporterHandler = (type: ExporterType) => void;

let exporterHandler: ExporterHandler | null = null;

export function registerExporterHandler(handler: ExporterHandler): () => void {
  exporterHandler = handler;
  return () => {
    if (exporterHandler === handler) {
      exporterHandler = null;
    }
  };
}

export function triggerExport(type: ExporterType): void {
  if (exporterHandler) {
    exporterHandler(type);
  }
}

let isOutlineOpen = $state<boolean>(false);
export function getIsOutlineOpen() { return isOutlineOpen; }
export function setIsOutlineOpen(open: boolean) { isOutlineOpen = open; }
export function toggleOutline() { isOutlineOpen = !isOutlineOpen; }


