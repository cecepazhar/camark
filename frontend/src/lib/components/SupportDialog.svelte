<script lang="ts">
  // Susunannya mengikuti dialog dukungan CACalm. Link, QRIS, dan alamat BTC
  // berasal dari salinan donation.json; jangan mengetik ulang di sini.
  import donation from '$lib/data/donation.json';
  import { t } from '$lib/i18n/index.svelte';
  import { support } from '$lib/stores/support.svelte';

  const HEART = 'M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7z';
  const EXTERNAL = 'M15 3h6v6 M10 14L21 3 M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6';
  const ICONS: Record<string, string> = {
    kofi: 'M10 2v2 M14 2v2 M6 2v2 M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1',
    github: 'M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.4 5.4 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4 M9 18c-4.51 2-5-2-7-2',
    paypal: EXTERNAL
  };
  const CARD = 'w-full flex items-center gap-3 rounded-xl p-3 text-left border border-neutral-200 dark:border-neutral-800 hover:border-sky-500/50 hover:bg-neutral-50 dark:hover:bg-neutral-900 transition-colors';
  const PANEL = 'rounded-xl border border-neutral-200 dark:border-neutral-800 p-3 text-center';
  const MUTED = 'text-neutral-500 dark:text-neutral-400';

  let showQris = $state(false);
  let copied = $state(false);

  function close() {
    support.open = false;
    showQris = false;
    copied = false;
  }

  // Fase capture: Escape hanya menutup dialog ini, bukan dialog About di bawahnya.
  function onKeydown(e: KeyboardEvent) {
    if (support.open && e.key === 'Escape') {
      e.stopPropagation();
      close();
    }
  }

  async function copyBtc() {
    try {
      await navigator.clipboard.writeText(donation.btc.address);
      copied = true;
    } catch {
      // Alamat tetap bisa dipilih dan disalin manual.
      copied = false;
    }
  }
</script>

<svelte:window onkeydowncapture={onKeydown} />

{#snippet icon(path: string, cls: string)}
  <svg class={cls} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={path} /></svg>
{/snippet}

{#snippet badge(path: string)}
  <span class="w-9 h-9 shrink-0 rounded-lg flex items-center justify-center bg-sky-500/10 text-sky-600 dark:text-sky-400">
    {@render icon(path, 'w-4 h-4')}
  </span>
{/snippet}

{#if support.open}
  <div class="fixed inset-0 z-[110] flex items-center justify-center p-4">
    <button type="button" class="absolute inset-0 bg-black/65 cursor-default" aria-label={t('common.close')} onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="support-title"
      class="no-drag relative w-[min(94vw,460px)] {showQris ? 'md:w-[min(96vw,980px)]' : 'md:w-[min(96vw,740px)]'} max-h-[92vh] overflow-y-auto rounded-2xl border border-neutral-200 dark:border-neutral-800 bg-white dark:bg-[#141414] text-neutral-900 dark:text-neutral-100 shadow-2xl"
    >
      <div class="flex items-center justify-between gap-3 border-b border-neutral-200 dark:border-neutral-800 px-5 py-4">
        <h2 id="support-title" class="flex items-center gap-2.5 text-base font-semibold">
          {@render badge(HEART)}
          {t('about.supportTitle')}
        </h2>
        <button type="button" onclick={close} aria-label={t('common.close')} class="p-1.5 rounded-lg {MUTED} hover:bg-neutral-100 dark:hover:bg-neutral-800">
          {@render icon('M18 6 6 18 M6 6l12 12', 'w-4 h-4')}
        </button>
      </div>

      <div class="p-5 grid gap-4 md:items-start {showQris ? 'md:grid-cols-[minmax(0,1fr)_250px_230px]' : 'md:grid-cols-[minmax(0,1fr)_230px]'}">
        <div class="space-y-3">
          <div class="flex items-center gap-3">
            <img src="/donation/avatar.png" alt={donation.founder.name} class="w-16 h-16 shrink-0 rounded-full object-cover bg-white" />
            <div>
              <div class="text-sm font-semibold">{donation.founder.name}</div>
              <div class="text-xs {MUTED}">{donation.founder.title}</div>
            </div>
          </div>
          <p class="text-sm text-neutral-700 dark:text-neutral-300">{t('about.supportIntro')}</p>
          {#each donation.links as link (link.id)}
            <a href={link.url} target="_blank" rel="noreferrer" class={CARD}>
              {@render badge(ICONS[link.id] ?? HEART)}
              <span class="min-w-0 flex-1">
                <span class="block text-sm font-semibold">{link.label}</span>
                <span class="block text-xs truncate {MUTED}">{t(`about.via.${link.id}`)}</span>
              </span>
              {@render icon(EXTERNAL, `w-4 h-4 ${MUTED}`)}
            </a>
          {/each}
          {#if donation.qris.show}
            <button type="button" aria-expanded={showQris} onclick={() => (showQris = !showQris)} class={CARD}>
              {@render badge(HEART)}
              <span class="min-w-0 flex-1">
                <span class="block text-sm font-semibold">QRIS</span>
                <span class="block text-xs truncate {MUTED}">{t('about.via.qris')}</span>
              </span>
              <span class="text-xs {MUTED}">{showQris ? t('about.hide') : t('about.show')}</span>
            </button>
          {/if}
          <p class="text-xs {MUTED}">{donation.note}</p>
        </div>

        {#if donation.qris.show && showQris}
          <figure class={PANEL}>
            <img src="/donation/qris.png" alt={`QRIS ${donation.qris.merchant}`} class="mx-auto w-full max-w-[260px] rounded-lg bg-white" />
            <figcaption class="mt-2 text-xs {MUTED}">{t('about.via.qris')}</figcaption>
          </figure>
        {/if}
        {#if donation.btc.show}
          <figure class={PANEL}>
            <figcaption class="mb-2 text-xs font-semibold">{t('about.btc')}</figcaption>
            <img src="/donation/btc.png" alt={`QR ${donation.btc.address}`} class="mx-auto w-full max-w-[180px] rounded-lg bg-white" />
            <code class="mt-2 block break-all select-all text-[11px] {MUTED}">{donation.btc.address}</code>
            <button type="button" onclick={copyBtc} class="mt-2 rounded-full px-3 py-1.5 text-xs border border-neutral-300 dark:border-neutral-700 hover:bg-neutral-100 dark:hover:bg-neutral-800">
              {copied ? t('about.copied') : t('about.copy')}
            </button>
          </figure>
        {/if}
      </div>
    </div>
  </div>
{/if}
