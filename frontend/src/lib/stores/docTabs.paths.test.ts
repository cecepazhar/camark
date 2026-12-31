import { afterEach, expect, it, vi } from 'vitest';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

it('upgrades tabs an older version stored with Windows paths', async () => {
  vi.stubGlobal('navigator', { userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' });
  vi.resetModules();
  const { readStoredTabs } = await import('./docTabs.svelte');
  const stored = ['C:\\Notes\\a.md', '\\\\?\\C:\\Notes\\a.md', 'vault://1'].map((path) => ({
    id: path,
    path,
    title: path.startsWith('vault') ? '🔒 x/y' : path,
    isVault: path.startsWith('vault'),
  }));
  expect(readStoredTabs(JSON.stringify(stored)).map((t) => [t.id, t.path, t.title])).toEqual([
    ['C:/Notes/a.md', 'C:/Notes/a.md', 'a.md'],
    ['vault://1', 'vault://1', '🔒 x/y'],
  ]);
});
