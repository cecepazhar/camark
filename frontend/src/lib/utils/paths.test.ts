import { describe, expect, it } from 'vitest';
import {
  baseName,
  breadcrumbs,
  dirName,
  isAbsolutePath,
  isInside,
  isRootPath,
  joinPath,
  normalizePath,
  toAppPath,
  toNativePath,
  trimTrailingSlash,
} from './paths';

describe('paths', () => {
  it('converts Windows paths, and leaves other systems alone', () => {
    expect(toAppPath('C:\\Notes\\a b.md', true)).toBe('C:/Notes/a b.md');
    expect(toAppPath('\\\\?\\C:\\Notes\\a.md', true)).toBe('C:/Notes/a.md');
    expect(toAppPath('\\\\server\\share\\a.md', true)).toBe('//server/share/a.md');
    expect(toAppPath('\\\\?\\UNC\\server\\share\\a.md', true)).toBe('//server/share/a.md');
    expect(toAppPath('.\\a.md', true)).toBe('./a.md');
    expect(toAppPath('vault://1', true)).toBe('vault://1');
    expect(toAppPath('/home/u/odd\\name.md', false)).toBe('/home/u/odd\\name.md');
    expect(toNativePath('C:/Notes/a.md', true)).toBe('C:\\Notes\\a.md');
    expect(toNativePath('//server/share/a.md', true)).toBe('\\\\server\\share\\a.md');
    expect(toNativePath('vault://1', true)).toBe('vault://1');
    expect(toNativePath('/home/u/a.md', false)).toBe('/home/u/a.md');
  });

  it('finds the containing folder and stops at the root', () => {
    expect(dirName('C:/Notes/a.md')).toBe('C:/Notes');
    expect(dirName('C:/a.md')).toBe('C:/');
    expect(dirName('C:/')).toBe('C:/');
    expect(dirName('//server/share/a.md')).toBe('//server/share');
    expect(dirName('//server/share')).toBe('//server/share');
    expect(dirName('/home/a.md')).toBe('/home');
    expect(dirName('/a.md')).toBe('/');
    expect(dirName('notes/a.md')).toBe('notes');
    expect(dirName('a.md')).toBe('.');
  });

  it('knows absolute paths and roots', () => {
    for (const p of ['C:/a', 'C:/', '//server/share/a', '/a']) expect(isAbsolutePath(p)).toBe(true);
    for (const p of ['a.md', './a.md', 'vault://1', '.']) expect(isAbsolutePath(p)).toBe(false);
    for (const p of ['C:/', 'C:', '//server/share', '//server/share/', '/']) expect(isRootPath(p)).toBe(true);
    for (const p of ['C:/a', '//server/share/a', '/a', '.', '']) expect(isRootPath(p)).toBe(false);
  });

  it('joins and trims without breaking the root', () => {
    expect(joinPath('C:/', 'a.md')).toBe('C:/a.md');
    expect(joinPath('C:/Notes', 'a.md')).toBe('C:/Notes/a.md');
    expect(joinPath('.', 'a.md')).toBe('a.md');
    expect(joinPath('/', 'a.md')).toBe('/a.md');
    expect(trimTrailingSlash('C:/')).toBe('C:/');
    expect(trimTrailingSlash('C:/Notes//')).toBe('C:/Notes');
    expect(trimTrailingSlash('/')).toBe('/');
    expect(baseName('C:/Notes/a.md')).toBe('a.md');
    expect(baseName('a.md')).toBe('a.md');
  });

  it('checks containment on whole segments', () => {
    expect(isInside('C:/Notes/a.md', 'C:/Notes')).toBe(true);
    expect(isInside('C:/Notes', 'C:/Notes')).toBe(true);
    expect(isInside('C:/a.md', 'C:/')).toBe(true);
    expect(isInside('C:/Notes2/a.md', 'C:/Notes')).toBe(false);
  });

  it('collapses dots but keeps the root', () => {
    expect(normalizePath('C:/Notes/sub/../a.md')).toBe('C:/Notes/a.md');
    expect(normalizePath('C:/../../a.md')).toBe('C:/a.md');
    expect(normalizePath('//server/share/x/./../a.md')).toBe('//server/share/a.md');
    expect(normalizePath('/home//u/../a.md')).toBe('/home/a.md');
    expect(normalizePath('./notes/../a.md')).toBe('a.md');
  });

  it('builds breadcrumbs that open the right folder', () => {
    expect(breadcrumbs('C:/Notes/sub')).toEqual([
      { name: 'C:', path: 'C:/' },
      { name: 'Notes', path: 'C:/Notes' },
      { name: 'sub', path: 'C:/Notes/sub' },
    ]);
    expect(breadcrumbs('//server/share/x').map((c) => c.path)).toEqual(['//server/share', '//server/share/x']);
    expect(breadcrumbs('/home/u').map((c) => c.path)).toEqual(['/home', '/home/u']);
    expect(breadcrumbs('.')).toEqual([]);
  });
});
