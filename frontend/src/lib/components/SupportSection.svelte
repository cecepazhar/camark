<script lang="ts">
  // Blok About bersama semua produk. Data berasal dari salinan donation.json;
  // ubah di sumbernya, jangan mengetik ulang link atau teks di sini.
  import donation from '$lib/data/donation.json';
  import { t } from '$lib/i18n/index.svelte';
  import { support } from '$lib/stores/support.svelte';

  const host = (url: string) => url.split('//')[1];
</script>

<section class="flex flex-col items-center gap-3 text-center text-xs text-neutral-600 dark:text-neutral-300">
  <p class="leading-relaxed">{donation.about}</p>
  <div class="flex flex-wrap justify-center gap-2">
    {#each donation.sites as site (site)}
      <a href={site} target="_blank" rel="noreferrer" class="px-2.5 py-1 rounded-lg border border-neutral-200 dark:border-neutral-700 font-mono text-sky-600 dark:text-sky-400 hover:underline">{host(site)}</a>
    {/each}
  </div>
  <p class="leading-relaxed text-neutral-500 dark:text-neutral-400">{donation.note}</p>
  <button type="button" onclick={() => (support.open = true)} class="px-4 py-2 rounded-lg bg-sky-700 hover:bg-sky-800 text-white font-semibold">{t('about.support')}</button>
  <div class="flex items-center gap-2.5">
    <img src="/donation/avatar.png" alt={donation.founder.name} class="w-10 h-10 rounded-full bg-white" />
    <p class="text-left">
      <span class="block font-semibold text-neutral-900 dark:text-white">{donation.founder.name}</span>
      <span class="block text-neutral-500 dark:text-neutral-400">{donation.founder.title}</span>
    </p>
  </div>
</section>
