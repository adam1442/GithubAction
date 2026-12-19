import { HOME } from './fakeFs';

const USER = 'kekenik';

/** The mock file system is POSIX; Windows-like mock shells report it the way the real ones do (`C:\\Users\\kekenik\\…`). */
export function toWinPath(posix: string): string {
  const inHome = posix === HOME || posix.startsWith(`${HOME}/`);
  const rest = (inHome ? posix.slice(HOME.length) : posix).replace(/\//g, '\\');
  return `C:${inHome ? `\\Users\\${USER}` : ''}${rest}` || 'C:\\';
}

/** Inverse of `toWinPath`; POSIX input passes through unchanged. */
export function fromWinPath(p: string): string {
  const m = /^[A-Za-z]:(\\.*)?$/.exec(p);
  if (!m) return p;
  const rest = (m[1] ?? '').replace(/\\/g, '/');
  const home = new RegExp(`^/Users/${USER}(?=/|$)`, 'i').exec(rest);
  return home ? HOME + rest.slice(home[0].length) : rest || '/';
}

/** `file://<distro>/home/…` style OSC 7 for WSL and MSYS-style (`/c/Users/…`) for Git Bash. */
export const toMsysPath = (posix: string): string => toWinPath(posix).replace(/^([A-Za-z]):/, (_m, d: string) => `/${d.toLowerCase()}`).replace(/\\/g, '/');
