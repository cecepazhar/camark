// Drives the boot splash. Desktop: CAFramework-style native splash window gets every step via
// `splash_step`, and `splash_ready` tells Rust to reveal the main window. The in-page boot
// splash in app.html stays as the fallback/overlay when the native window could not be created.

import { invoke } from '@tauri-apps/api/core';

type SplashMode = 'window' | 'overlay';
type SplashConfig = { mode: SplashMode; minMs: number; maxMs: number; enabled: boolean };
const MIN_MS = 1000;
const MAX_MS = 2800;

type BootApi = {
  start: number;
  lang?: string;
  config?: SplashConfig;
  step: (text: string, pct?: number) => void;
  done: () => void;
};

// The splash runs before i18n is loaded, so its few lines are kept here.
const STEPS = {
  en: { workspace: 'Loading workspace…', editor: 'Preparing editor…', fonts: 'Loading fonts…', ready: 'Ready' },
  id: { workspace: 'Memuat workspace…', editor: 'Menyiapkan editor…', fonts: 'Memuat font…', ready: 'Siap' }
};
const api = (): BootApi | undefined => (typeof window !== 'undefined' ? (window as any).__camarkBoot : undefined);

// rAF never fires while the window is hidden/occluded, so cap the wait.
const frame = () =>
  Promise.race([
    new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
    new Promise<void>((r) => setTimeout(r, 120))
  ]);
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const settle = (p: Promise<unknown>) => p.then(() => undefined, () => undefined);

/** Warm-up work that makes the first interactions instant; each step is best-effort. */
async function warmUp(step: BootApi['step'], lang?: string) {
  const s = lang === 'id' ? STEPS.id : STEPS.en;
  step(s.workspace, 35);
  // Restore open document tabs now so the editor opens with them already parsed.
  await settle(import('$lib/stores/docTabs.svelte'));

  step(s.editor, 60);
  await settle(
    Promise.all([
      import('@codemirror/view'),
      import('@codemirror/state'),
      import('@codemirror/commands'),
      import('@codemirror/language'),
      import('@codemirror/lang-markdown'),
      // KaTeX is lazy (see markdownRender.ts); fetch it now so the first preview is instant.
      import('$lib/utils/markdownRender').then((m) => m.ensureKatex())
    ])
  );

  step(s.fonts, 80);
  if (document.fonts?.ready) await Promise.race([settle(document.fonts.ready), sleep(400)]);

  step(s.ready, 95);
  await frame(); // let the real UI paint underneath before the splash fades
}

let finished = false;

export async function finishBoot(): Promise<void> {
  const boot = api();
  if (!boot || finished) return;
  finished = true;

  const cfg: SplashConfig = boot.config ?? { mode: 'overlay', minMs: MIN_MS, maxMs: MAX_MS, enabled: true };
  const windowMode = cfg.mode === 'window';
  // Panggilan ke jendela splash dirangkai berurutan supaya teks langkah tidak tertukar.
  let chain: Promise<unknown> = Promise.resolve();
  const step = (text: string, pct?: number) => {
    if (windowMode) chain = chain.then(() => invoke('splash_step', { text, pct: pct ?? null })).catch(() => {});
    else boot.step(text, pct);
  };

  await Promise.race([warmUp(step, boot.lang), sleep(cfg.maxMs || MAX_MS)]);

  if (windowMode) {
    // Rust yang menahan splash sampai min_ms lalu menampilkan jendela utama.
    boot.done();
    await chain;
    await invoke('splash_ready').catch(() => {});
    return;
  }
  const elapsed = performance.now() - boot.start;
  if (cfg.enabled && elapsed < cfg.minMs) await sleep(cfg.minMs - elapsed);
  boot.done();
}
