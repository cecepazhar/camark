import { invoke } from '@tauri-apps/api/core';

/** Mirrors `caf_app_lib::Edition`: which build is running, not whether a licence is active. */
export type AppEdition = 'pro' | 'community';

export const appEdition = () => invoke<AppEdition>('app_edition');
