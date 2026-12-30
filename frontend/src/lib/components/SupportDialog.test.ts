import { describe, expect, it } from 'vitest';
import { flushSync, mount } from 'svelte';
import donation from '$lib/data/donation.json';
import { support } from '$lib/stores/support.svelte';
import SupportDialog from './SupportDialog.svelte';

describe('SupportDialog', () => {
  it('menampilkan semua link, membuka QRIS hanya saat diminta, tanpa rekening', () => {
    support.open = true;
    mount(SupportDialog, { target: document.body });
    flushSync();

    for (const link of donation.links) {
      expect(document.querySelector(`a[href="${link.url}"]`)).not.toBeNull();
    }
    expect(document.body.innerHTML).not.toContain('about.via.');
    expect(document.body.innerHTML).not.toContain(donation.bank.number);
    expect(document.body.textContent?.includes(donation.btc.address)).toBe(donation.btc.show);
    expect(document.querySelector('img[src="/donation/qris.png"]')).toBeNull();

    if (donation.qris.show) {
      document.querySelector<HTMLButtonElement>('button[aria-expanded]')!.click();
      flushSync();
      expect(document.querySelector('img[src="/donation/qris.png"]')).not.toBeNull();
    }

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    flushSync();
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});
