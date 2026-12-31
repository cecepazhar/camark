/**
 * Saves the document in the editor: debounced while typing, and on demand before the editor
 * lets go of it (tab switch, close, another file, app exit).
 *
 * Saves never overlap, and text only counts as saved once a write of that text succeeded. A
 * failed save keeps the document pending, so the next edit or flush tries again.
 */
export interface DocSaverOptions<S> {
  /** What to save right now, or null when the editor holds nothing that belongs on disk. */
  snapshot: () => S | null;
  write: (snapshot: S) => Promise<void>;
  /** `clean` is false when the user typed on while the write was running. */
  onSaved: (snapshot: S, clean: boolean) => void;
  onError: (snapshot: S, error: unknown) => void;
  delayMs: number;
}

export interface DocSaver {
  /** The document changed: save it after the debounce delay. */
  schedule: () => void;
  /** Saves pending changes now. Resolves to false when they could not be saved. */
  flush: () => Promise<boolean>;
  /** Forgets pending changes (the user chose to lose them, or they were stored elsewhere). */
  discard: () => void;
  /**
   * Call before the editor drops the document. Resolves to true when it may go: everything is
   * saved, or `confirmDiscard` said to lose the unsaved text.
   */
  leave: (confirmDiscard: () => Promise<boolean>) => Promise<boolean>;
  readonly pending: boolean;
}

export function createDocSaver<S>(options: DocSaverOptions<S>): DocSaver {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending = false;
  let queue: Promise<boolean> = Promise.resolve(true);

  async function saveAll(): Promise<boolean> {
    // Loops because the user can type during a write.
    while (pending) {
      const snapshot = options.snapshot();
      pending = false;
      if (snapshot === null) return true;
      try {
        await options.write(snapshot);
      } catch (error) {
        pending = true;
        options.onError(snapshot, error);
        return false;
      }
      options.onSaved(snapshot, !pending);
    }
    return true;
  }

  function flush(): Promise<boolean> {
    clearTimeout(timer);
    queue = queue.then(saveAll);
    return queue;
  }

  function discard(): void {
    clearTimeout(timer);
    pending = false;
  }

  return {
    schedule() {
      pending = true;
      clearTimeout(timer);
      timer = setTimeout(() => void flush(), options.delayMs);
    },
    flush,
    discard,
    async leave(confirmDiscard) {
      if (await flush()) return true;
      if (!(await confirmDiscard())) return false;
      discard();
      return true;
    },
    get pending() {
      return pending;
    },
  };
}
