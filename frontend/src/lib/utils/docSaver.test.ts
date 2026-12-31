import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDocSaver } from './docSaver';

/** A stand-in editor: one open document, and a "disk" the saver writes to. */
function setup() {
  const doc = { path: 'a.md' as string | null, text: '' };
  const disk: Record<string, string> = {};
  const state = { fail: false, saved: [] as boolean[], errors: 0, gate: null as Promise<void> | null };
  const saver = createDocSaver({
    snapshot: () => (doc.path ? { path: doc.path, text: doc.text } : null),
    write: async (s) => {
      if (state.gate) await state.gate;
      if (state.fail) throw new Error('disk full');
      disk[s.path] = s.text;
    },
    onSaved: (_s, clean) => state.saved.push(clean),
    onError: () => state.errors++,
    delayMs: 600,
  });
  const type = (text: string) => {
    doc.text = text;
    saver.schedule();
  };
  return { doc, disk, state, saver, type };
}

describe('docSaver', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('saves once after the user stops typing', async () => {
    const { disk, state, type } = setup();
    type('h');
    type('hello');
    await vi.advanceTimersByTimeAsync(599);
    expect(disk).toEqual({});
    await vi.advanceTimersByTimeAsync(1);
    expect(disk).toEqual({ 'a.md': 'hello' });
    expect(state.saved).toEqual([true]);
  });

  it('keeps text typed right before switching documents', async () => {
    const { doc, disk, saver, type } = setup();
    type('last words');
    expect(await saver.leave(async () => false)).toBe(true);
    doc.path = 'b.md';
    doc.text = 'other';
    await vi.advanceTimersByTimeAsync(5000);
    expect(disk).toEqual({ 'a.md': 'last words' });
  });

  it('saves text typed while a write was running before letting go', async () => {
    const { disk, state, saver, type } = setup();
    let open = () => {};
    state.gate = new Promise((r) => (open = r));
    type('one');
    const left = saver.leave(async () => false);
    await Promise.resolve();
    await Promise.resolve();
    type('one two');
    open();
    expect(await left).toBe(true);
    expect(disk).toEqual({ 'a.md': 'one two' });
    expect(state.saved).toEqual([false, true]);
  });

  it('stays on the document when saving fails and the user does not discard', async () => {
    const { disk, state, saver, type } = setup();
    state.fail = true;
    type('precious');
    expect(await saver.leave(async () => false)).toBe(false);
    expect(saver.pending).toBe(true);
    expect(state.errors).toBe(1);
    expect(state.saved).toEqual([]);

    state.fail = false;
    expect(await saver.flush()).toBe(true);
    expect(disk).toEqual({ 'a.md': 'precious' });
  });

  it('lets go without saving when the user discards', async () => {
    const { disk, state, saver, type } = setup();
    state.fail = true;
    type('junk');
    expect(await saver.leave(async () => true)).toBe(true);
    state.fail = false;
    await vi.advanceTimersByTimeAsync(5000);
    expect(disk).toEqual({});
  });

  it('does not write or ask when nothing changed', async () => {
    const { disk, saver } = setup();
    const ask = vi.fn(async () => false);
    expect(await saver.leave(ask)).toBe(true);
    expect(ask).not.toHaveBeenCalled();
    expect(disk).toEqual({});
  });
});
