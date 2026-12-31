/**
 * File paths inside the frontend always use `/`, on Windows too: `C:/notes/a.md`,
 * `//server/share/a.md`. The backend sends them that way (`app_paths.rs`) and accepts them.
 * Paths from anywhere else (file dialog, typed text, saved settings) go through `toAppPath`.
 * `toNativePath` is for showing or copying a path.
 */

const onWindows = typeof navigator !== 'undefined' && /Windows/i.test(navigator.userAgent);

/** `C:/`, `//server/share` or `/`: the part of an absolute path that has no parent. */
const ROOT = /^(?:\/\/[^/]+\/[^/]+|[A-Za-z]:(?:\/|$)|\/)/;

export function toAppPath(path: string, windows = onWindows): string {
  // Elsewhere a backslash is a legal character in a file name.
  if (!windows || path.startsWith('vault://')) return path;
  return path
    .replace(/^\\\\\?\\UNC\\/i, '\\\\')
    .replace(/^\\\\\?\\/, '')
    .replace(/\\/g, '/');
}

export function toNativePath(path: string, windows = onWindows): string {
  if (!windows || path.startsWith('vault://')) return path;
  return path.replace(/\//g, '\\');
}

function rootOf(path: string): string {
  const root = ROOT.exec(path)?.[0] ?? '';
  return /^[A-Za-z]:$/.test(root) ? `${root}/` : root;
}

export function isAbsolutePath(path: string): boolean {
  return ROOT.test(path);
}

export function isRootPath(path: string): boolean {
  return isAbsolutePath(path) && trimTrailingSlash(path) === rootOf(path);
}

/** Drops trailing slashes, but keeps the one in `/` and `C:/`. */
export function trimTrailingSlash(path: string): string {
  const root = rootOf(path);
  const trimmed = path.replace(/\/+$/, '');
  return trimmed.length < root.length ? root : trimmed;
}

export function baseName(path: string): string {
  return path.slice(path.lastIndexOf('/') + 1);
}

/** The containing folder. A root is its own parent; a bare name gives `.`. */
export function dirName(path: string): string {
  const clean = trimTrailingSlash(path);
  const root = rootOf(clean);
  const slash = clean.lastIndexOf('/');
  if (slash < root.length || slash === -1) return root || '.';
  return clean.slice(0, slash);
}

export function joinPath(dir: string, name: string): string {
  if (dir === '' || dir === '.') return name;
  return dir.endsWith('/') ? dir + name : `${dir}/${name}`;
}

/** Whether `path` is `dir` or lies inside it. */
export function isInside(path: string, dir: string): boolean {
  return path === dir || path.startsWith(joinPath(dir, ''));
}

/** Collapses `.`, `..` and repeated slashes without touching the filesystem. */
export function normalizePath(path: string): string {
  const root = rootOf(path);
  const out: string[] = [];
  for (const part of path.slice(root.length).split('/')) {
    if (part === '..') out.pop();
    else if (part !== '.' && part !== '') out.push(part);
  }
  return root ? joinPath(root, out.join('/')) : out.join('/');
}

/** Clickable steps from the root down to `path`. */
export function breadcrumbs(path: string): { name: string; path: string }[] {
  if (path === '' || path === '.') return [];
  const clean = trimTrailingSlash(path);
  const root = rootOf(clean);
  const steps = root && root !== '/' ? [{ name: root.replace(/\/$/, ''), path: root }] : [];
  let current = root;
  for (const name of clean.slice(root.length).split('/').filter(Boolean)) {
    current = joinPath(current, name);
    steps.push({ name, path: current });
  }
  return steps;
}

