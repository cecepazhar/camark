<script lang="ts">
  import { toNativePath } from '$lib/utils/paths';
  import { t } from '$lib/i18n/index.svelte';
  import FileTreeNode from './FileTreeNode.svelte';
  import type { FileNode } from '$lib/types/fileTree';

  interface Props {
    node: FileNode;
    depth?: number;
    currentFilePath: string | null;
    selectedNodePath?: string | null;
    expandedDirs: Set<string>;
    onOpenFile: (node: FileNode) => void;
    onToggleDir: (path: string) => void;
    onSelectNode?: (node: FileNode) => void;
    onContextMenu?: (e: MouseEvent, node: FileNode) => void;
    onQuickNewFile?: (node: FileNode) => void;
    onQuickNewFolder?: (node: FileNode) => void;
    onDropOnDir?: (srcPath: string, dirPath: string) => void;
  }

  let {
    node,
    depth = 0,
    currentFilePath,
    selectedNodePath = null,
    expandedDirs,
    onOpenFile,
    onToggleDir,
    onSelectNode,
    onContextMenu,
    onQuickNewFile,
    onQuickNewFolder,
    onDropOnDir
  }: Props = $props();

  let isDropTarget = $state(false);
  const DND_TYPE = 'application/x-camark-file';

  let isExpanded = $derived(expandedDirs.has(node.path));
  let isSelected = $derived(
    !node.is_dir && (currentFilePath === node.path || selectedNodePath === node.path)
  );

  function handleContextMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    onSelectNode?.(node);
    onContextMenu?.(e, node);
  }
</script>

<div class="w-full">
  {#if node.is_dir}
    <div
      class="w-full flex items-center rounded-lg transition-colors select-none group {isDropTarget ? 'ring-1 ring-cyan-400 bg-cyan-500/10' : ''} {isSelected ? 'bg-amber-500/15 text-amber-600 dark:text-amber-300 font-medium' : 'text-neutral-700 dark:text-neutral-300 hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60 hover:text-neutral-900 dark:hover:text-white'}"
      style="padding-left: {depth * 14 + 6}px; padding-right: 4px;"
      oncontextmenu={handleContextMenu}
      ondragover={(e) => {
        if (onDropOnDir && e.dataTransfer?.types.includes(DND_TYPE)) {
          e.preventDefault();
          e.dataTransfer.dropEffect = 'move';
          isDropTarget = true;
        }
      }}
      ondragleave={() => (isDropTarget = false)}
      ondrop={(e) => {
        isDropTarget = false;
        const raw = e.dataTransfer?.getData(DND_TYPE);
        if (!raw || !onDropOnDir) return;
        e.preventDefault();
        try {
          const payload = JSON.parse(raw) as { path: string; isVault?: boolean };
          if (!payload.isVault && payload.path) onDropOnDir(payload.path, node.path);
        } catch {
          /* ignore foreign payloads */
        }
      }}
      role="presentation"
    >
      <button
        type="button"
        onclick={() => {
          onSelectNode?.(node);
          onToggleDir(node.path);
        }}
        class="flex-1 min-w-0 flex items-center gap-1.5 py-1.5 text-left"
        title={toNativePath(node.path)}
        aria-expanded={isExpanded}
      >
        <!-- Chevron expand/collapse -->
        <span class="w-3.5 h-3.5 flex items-center justify-center shrink-0 text-neutral-400 group-hover:text-neutral-600 dark:group-hover:text-neutral-200 transition-transform {isExpanded ? 'rotate-90' : ''}">
          <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M9 5l7 7-7 7" />
          </svg>
        </span>

        <!-- Folder Open vs Closed Icon -->
        {#if isExpanded}
          <svg class="w-3.5 h-3.5 text-amber-500 shrink-0" fill="currentColor" viewBox="0 0 24 24">
            <path d="M19 20H5a2 2 0 01-2-2V6a2 2 0 012-2h5l2 2h7a2 2 0 012 2v1h-8a2 2 0 00-1.9 1.37L4.1 18.25A2 2 0 005 20zm2-8H7.23a1 1 0 00-.95.68L4 19h16a1 1 0 001-1v-5a1 1 0 00-1-1z" />
          </svg>
        {:else}
          <svg class="w-3.5 h-3.5 text-amber-500 shrink-0" fill="currentColor" viewBox="0 0 24 24">
            <path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z" />
          </svg>
        {/if}

        <span class="truncate text-xs font-mono">{node.name}</span>
      </button>

      <!-- Directory Hover Action Triggers -->
      <div class="hidden group-hover:flex items-center gap-0.5 ml-auto shrink-0 pr-1">
        {#if onQuickNewFile}
          <button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              onQuickNewFile?.(node);
            }}
            class="p-1 rounded hover:bg-neutral-300 dark:hover:bg-neutral-700 text-neutral-400 hover:text-cyan-500 transition-colors"
            title={t('a11y.newFileIn', { name: node.name })}
            aria-label={t('a11y.newFile')}
          >
            <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M12 4v16m8-8H4" />
            </svg>
          </button>
        {/if}
        {#if onQuickNewFolder}
          <button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              onQuickNewFolder?.(node);
            }}
            class="p-1 rounded hover:bg-neutral-300 dark:hover:bg-neutral-700 text-neutral-400 hover:text-amber-500 transition-colors"
            title={t('a11y.newFolderIn', { name: node.name })}
            aria-label={t('a11y.newFolder')}
          >
            <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 13h6m-3-3v6m-9 1V7a2 2 0 012-2h4l2 2h6a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" />
            </svg>
          </button>
        {/if}
        {#if onContextMenu}
          <button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              handleContextMenu(e);
            }}
            class="p-1 rounded hover:bg-neutral-300 dark:hover:bg-neutral-700 text-neutral-400 hover:text-neutral-200 transition-colors"
            title={t('a11y.moreOptions')}
            aria-label={t('a11y.more')}
          >
            <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M12 5v.01M12 12v.01M12 19v.01" />
            </svg>
          </button>
        {/if}
      </div>
    </div>

    {#if isExpanded && node.children && node.children.length > 0}
      <div class="flex flex-col space-y-0.5">
        {#each node.children as child (child.path)}
          <FileTreeNode
            node={child}
            depth={depth + 1}
            {currentFilePath}
            {selectedNodePath}
            {expandedDirs}
            {onOpenFile}
            {onToggleDir}
            {onSelectNode}
            {onContextMenu}
            {onQuickNewFile}
            {onQuickNewFolder}
            {onDropOnDir}
          />
        {/each}
      </div>
    {:else if isExpanded && (!node.children || node.children.length === 0)}
      <div
        class="text-[11px] text-neutral-400 dark:text-neutral-500 italic py-1"
        style="padding-left: {(depth + 1) * 14 + 18}px;"
      >
        {t('ui.tree.empty')}
      </div>
    {/if}
  {:else}
    <div
      class="w-full flex items-center rounded-lg transition-colors select-none group {isSelected ? 'bg-cyan-500/15 text-cyan-600 dark:text-cyan-300 font-medium' : 'text-neutral-600 dark:text-neutral-400 hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60 hover:text-neutral-900 dark:hover:text-white'}"
      style="padding-left: {depth * 14 + 16}px; padding-right: 4px;"
      oncontextmenu={handleContextMenu}
      role="presentation"
    >
      <button
        type="button"
        draggable="true"
        ondragstart={(e) => {
          if (e.dataTransfer) {
            const payload = JSON.stringify({
              path: node.path,
              name: node.name,
              isVault: false,
            });
            e.dataTransfer.setData('application/x-camark-file', payload);
            e.dataTransfer.setData('text/plain', node.path);
            e.dataTransfer.effectAllowed = 'copyMove';
          }
        }}
        onclick={() => {
          onSelectNode?.(node);
          onOpenFile(node);
        }}
        class="flex-1 min-w-0 flex items-center gap-1.5 py-1.5 text-left cursor-grab active:cursor-grabbing"
        title={toNativePath(node.path)}
      >
        <!-- File Type Icons -->
        {#if node.name.endsWith('.rs')}
          <span class="text-orange-500 font-bold text-[9px] font-mono shrink-0 w-3.5 text-center">RS</span>
        {:else if node.name.endsWith('.py') || node.name.endsWith('.pyw')}
          <span class="text-yellow-500 font-bold text-[9px] font-mono shrink-0 w-3.5 text-center">PY</span>
        {:else if node.name.endsWith('.js') || node.name.endsWith('.ts') || node.name.endsWith('.jsx') || node.name.endsWith('.tsx')}
          <span class="text-cyan-400 font-bold text-[9px] font-mono shrink-0 w-3.5 text-center">JS</span>
        {:else if node.name.endsWith('.json')}
          <span class="text-amber-400 font-bold text-[9px] font-mono shrink-0 w-3.5 text-center">{`{}`}</span>
        {:else if node.name.endsWith('.toml') || node.name.endsWith('.yaml') || node.name.endsWith('.yml')}
          <span class="text-purple-400 font-bold text-[9px] font-mono shrink-0 w-3.5 text-center">⚙</span>
        {:else if node.name.endsWith('.html') || node.name.endsWith('.css') || node.name.endsWith('.svelte')}
          <span class="text-rose-400 font-bold text-[9px] font-mono shrink-0 w-3.5 text-center">&lt;&gt;</span>
        {:else}
          <svg class="w-3.5 h-3.5 text-cyan-500 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 12h6m-6 4h6m2 5H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" />
          </svg>
        {/if}

        <span class="truncate text-xs font-mono">{node.name}</span>
      </button>

      <!-- File Hover Action Triggers -->
      <div class="hidden group-hover:flex items-center gap-0.5 ml-auto shrink-0 pr-1">
        {#if onContextMenu}
          <button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              handleContextMenu(e);
            }}
            class="p-1 rounded hover:bg-neutral-300 dark:hover:bg-neutral-700 text-neutral-400 hover:text-neutral-200 transition-colors"
            title={t('a11y.moreOptions')}
            aria-label={t('a11y.more')}
          >
            <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5" d="M12 5v.01M12 12v.01M12 19v.01" />
            </svg>
          </button>
        {/if}
      </div>
    </div>
  {/if}
</div>
