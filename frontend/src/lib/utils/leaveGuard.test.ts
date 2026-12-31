import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.hoisted(() => vi.fn(async (_cmd: string, _args?: unknown) => {}));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

import { handleCloseRequested, registerLeaveGuard } from './leaveGuard';

const answers = () => invoke.mock.calls.map(([, args]) => (args as { confirmed: boolean }).confirmed);

describe('closing the app', () => {
  beforeEach(() => invoke.mockClear());

  it('closes when no page holds unsaved work', async () => {
    await handleCloseRequested();
    expect(answers()).toEqual([false, true]);
  });

  it('waits for the page, and stays open when it says no', async () => {
    const unregister = registerLeaveGuard(async () => false);
    await handleCloseRequested();
    expect(answers()).toEqual([false]);
    unregister();
  });

  it('asks the page once when X is clicked repeatedly', async () => {
    let answer = (_ok: boolean) => {};
    const guard = vi.fn(() => new Promise<boolean>((r) => (answer = r)));
    const unregister = registerLeaveGuard(guard);
    const first = handleCloseRequested();
    await handleCloseRequested();
    answer(true);
    await first;
    expect(guard).toHaveBeenCalledTimes(1);
    expect(answers().filter(Boolean)).toHaveLength(1);
    unregister();
  });
});
