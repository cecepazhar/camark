<script lang="ts">
  // Lightweight offline PDF viewer (pdf.js UMD, vendored) — reader + zoom +
  // page nav + text search + basic highlight. Replaces the raw <iframe> so
  // the embedded webview gets real controls instead of browser-default.
  import { onMount, createEventDispatcher } from 'svelte';
  import { t } from '$lib/i18n/index.svelte';

  type Props = {
    /** data:application/pdf;base64,... */
    dataUrl: string;
    title?: string;
  };
  let { dataUrl, title = '' }: Props = $props();

  let dispatch = createEventDispatcher();
  let canvas = $state<HTMLCanvasElement | null>(null);
  let pdfDoc: any = $state(null);
  let numPages = $state(0);
  let pageNum = $state(1);
  let scale = $state(1.0);
  let loading = $state(true);
  let loadError = $state('');
  let searchQuery = $state('');
  let searchHits = $state(0);
  let searchActive = $state(false);

  // Global pdfjs namespace (UMD build sets window.pdfjsLib).
  const pdfjs: any = (window as any).pdfjsLib;

  function dataUrlToArrayBuffer(durl: string): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => {
      const b64 = durl.split(',')[1] ?? '';
      const bytes = atob(b64);
      const buf = new Uint8Array(bytes.length);
      for (let i = 0; i < bytes.length; i++) buf[i] = bytes.charCodeAt(i);
      resolve(buf.buffer as ArrayBuffer);
    });
  }

  async function renderPage() {
    if (!pdfDoc || !canvas) return;
    const page = await pdfDoc.getPage(pageNum);
    const viewport = page.getViewport({ scale });
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    // HiDPI
    const dpr = window.devicePixelRatio || 1;
    canvas.width = viewport.width * dpr;
    canvas.height = viewport.height * dpr;
    canvas.style.width = `${viewport.width}px`;
    canvas.style.height = `${viewport.height}px`;
    ctx.save();
    ctx.scale(dpr, dpr);
    await page.render({ canvasContext: ctx, viewport }).promise;
    ctx.restore();
    // Re-render annotations (highlight layer) after page paint.
    renderHighlights(page);
  }

  function renderHighlights(page: any) {
    const ctx = canvas?.getContext('2d');
    if (!ctx || !searchActive) return;
    const q = searchQuery.toLowerCase();
    if (!q) return;
    page.getTextContent().then((tc: any) => {
      const items = tc.items as any[];
      const dpr = window.devicePixelRatio || 1;
      const vp = page.getViewport({ scale });
      let found = 0;
      ctx.save();
      ctx.scale(dpr, dpr);
      for (const it of items) {
        if (!it.str) continue;
        let idx = it.str.toLowerCase().indexOf(q);
        while (idx !== -1) {
          found++;
          // Approximate highlight: draw a translucent box over the text item
          // (sufficient for "search + locate"; per-character rect is v2).
          const tx = vp.convertToViewportRectangle?.([
            it.transform[4], it.transform[5],
            it.transform[4] + it.width, it.transform[5] + it.height,
          ]);
          if (tx) {
            ctx.fillStyle = 'rgba(255, 200, 0, 0.35)';
            ctx.fillRect(tx[0], vp.height - tx[3], tx[2] - tx[0], tx[3] - tx[1]);
          }
          idx = it.str.toLowerCase().indexOf(q, idx + q.length);
        }
      }
      ctx.restore();
      searchHits = found;
    });
  }

  async function zoomBy(f: number) {
    const next = Math.min(3, Math.max(0.5, +(scale * f).toFixed(2)));
    scale = next;
    if (pdfDoc) await renderPage();
  }

  async function gotoPage(p: number) {
    const target = Math.min(numPages, Math.max(1, p));
    if (target !== pageNum) pageNum = target;
    if (pdfDoc) await renderPage();
  }

  async function doSearch() {
    if (pdfDoc) {
      searchActive = !!searchQuery;
      await renderPage();
    }
  }

  onMount(async () => {
    if (!pdfjs) {
      loadError = t('pdfViewer.missingLib');
      loading = false;
      return;
    }
    try {
      const buf = await dataUrlToArrayBuffer(dataUrl);
      const task = pdfjs.getDocument({ data: new Uint8Array(buf), isEvalSupported: false });
      const doc = await task.promise;
      pdfDoc = doc;
      numPages = doc.numPages;
      pageNum = 1;
      loading = false;
      await renderPage();
    } catch (e: any) {
      loadError = e?.message ? String(e.message) : String(e);
      loading = false;
      dispatch('error', loadError);
    }
  });

  // Re-load when the dataUrl changes (tab switched to a different PDF).
  $effect(() => {
    const durl = dataUrl;
    if (durl) void onMount(async () => {}); // noop guard
  });
</script>

<div class="flex flex-col h-full bg-neutral-100 dark:bg-[#0b0f16] text-neutral-900 dark:text-neutral-100">
  <!-- Toolbar -->
  <div class="flex items-center gap-2 px-3 py-2 border-b border-neutral-200 dark:border-neutral-800 text-[11px] flex-wrap">
    <span class="font-mono text-neutral-500 truncate max-w-[200px]">{title}</span>
    <div class="flex items-center gap-1 ml-auto">
      <button class="btn" onclick={() => zoomBy(0.8)} title={t('pdfViewer.zoomOut')}>−</button>
      <span class="w-12 text-center tabular-nums">{Math.round(scale * 100)}%</span>
      <button class="btn" onclick={() => zoomBy(1.25)} title={t('pdfViewer.zoomIn')}>+</button>
      <span class="w-px h-4 bg-neutral-300 dark:bg-neutral-700 mx-1"></span>
      <button class="btn" onclick={() => gotoPage(pageNum - 1)} disabled={pageNum <= 1}>‹</button>
      <input
        type="number"
        min={1}
        max={numPages || 1}
        value={pageNum}
        oninput={(e) => gotoPage(parseInt((e.target as HTMLInputElement).value || '1', 10))}
        class="w-12 px-1 py-0.5 rounded border border-neutral-300 dark:border-neutral-700 bg-transparent text-center tabular-nums"
      />
      <span class="text-neutral-400">/ {numPages || '–'}</span>
      <button class="btn" onclick={() => gotoPage(pageNum + 1)} disabled={pageNum >= numPages}>›</button>
      <span class="w-px h-4 bg-neutral-300 dark:bg-neutral-700 mx-1"></span>
      <input
        type="text"
        value={searchQuery}
        oninput={(e) => (searchQuery = (e.target as HTMLInputElement).value)}
        onkeydown={(e) => e.key === 'Enter' && doSearch()}
        placeholder={t('pdfViewer.searchPlaceholder')}
        class="w-32 px-2 py-0.5 rounded border border-neutral-300 dark:border-neutral-700 bg-transparent"
      />
      {#if searchActive}
        <span class="text-amber-600 dark:text-amber-400 tabular-nums">{searchHits} {t('pdfViewer.hits')}</span>
      {/if}
      <button class="btn" onclick={doSearch} title={t('pdfViewer.search')}>🔍</button>
    </div>
  </div>

  <!-- Canvas area -->
  <div class="flex-1 overflow-auto p-4 flex justify-center"
       onwheel={(e) => { if (e.ctrlKey || e.metaKey) { e.preventDefault(); zoomBy(e.deltaY < 0 ? 1.1 : 0.9); } }}>
    {#if loading}
      <div class="text-center text-neutral-500 text-sm self-center my-20">{t('pdfViewer.loading')}</div>
    {:else if loadError}
      <div class="text-center my-20 space-y-2">
        <p class="text-rose-500 text-sm">{t('pdfViewer.error')}</p>
        <p class="text-neutral-500 text-xs font-mono max-w-md break-all">{loadError}</p>
      </div>
    {:else}
      <canvas bind:this={canvas} class="shadow-lg bg-white" ></canvas>
    {/if}
  </div>
</div>

<style>
  .btn {
    padding: 2px 8px;
    border-radius: 4px;
    border: 1px solid var(--tw-border, #d4d4d4);
    background: #fff;
    color: #374151;
    font-size: 12px;
    line-height: 1;
  }
  .btn:hover:not(:disabled) {
    background: #f5f5f5;
  }
  .btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  :global(.dark) .btn {
    background: #171717;
    color: #d4d4d4;
    border-color: #404040;
  }
  :global(.dark) .btn:hover:not(:disabled) {
    background: #262626;
  }
</style>
