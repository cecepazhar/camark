/**
 * Lets the page that holds unsaved work decide whether the app may close.
 *
 * Rust (`close_guard.rs`) holds every close request back and emits CLOSE_REQUESTED. We answer
 * through `window_close`: `confirmed: false` = "the UI is alive, wait for me", `true` = close.
 */
import { invoke } from '@tauri-apps/api/core';

export const CLOSE_REQUESTED = 'camark://close-requested';

type LeaveGuard = () => Promise<boolean>;
let guard: LeaveGuard | null = null;
let closing = false;

export function registerLeaveGuard(fn: LeaveGuard): () => void {
  guard = fn;
  return () => {
    if (guard === fn) guard = null;
  };
}

/** True when nothing unsaved stands in the way of closing or restarting the app. */
export async function mayLeave(): Promise<boolean> {
  return guard ? guard() : true;
}

export async function handleCloseRequested(): Promise<void> {
  await invoke('window_close', { confirmed: false });
  // A second click on X while the first is still saving or asking.
  if (closing) return;
  closing = true;
  try {
    if (await mayLeave()) await invoke('window_close', { confirmed: true });
  } finally {
    closing = false;
  }
}
