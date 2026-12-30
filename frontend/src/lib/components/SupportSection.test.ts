import { describe, expect, it } from 'vitest';
import { mount } from 'svelte';
import donation from '$lib/data/donation.json';
import SupportSection from './SupportSection.svelte';

describe('SupportSection', () => {
  mount(SupportSection, { target: document.body });
  const html = document.body.innerHTML;

  it('menampilkan cerita studio, catatan, tombol dukung, dan founder', () => {
    for (const text of [donation.about, donation.note, donation.founder.name, donation.founder.title]) {
      expect(html).toContain(text);
    }
    expect(html).toContain('/donation/avatar.png');
  });

  it('tidak menampilkan rekening atau alamat BTC di blok About', () => {
    expect(html).not.toContain(donation.bank.number);
    expect(html).not.toContain(donation.btc.address);
  });
});
