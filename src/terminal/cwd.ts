/** Working-directory parsing and translation. Pure functions (no DOM, no stores) so they can be unit-tested in Node. */

export type CwdProfileKind = 'powershell' | 'cmd' | 'gitbash' | 'wsl' | 'other';
export interface ParsedCwd { path: string; kind: 'win' | 'wsl'; distro?: string }
export interface CwdContext { profileKind?: CwdProfileKind; wslDistro?: string; home?: string }

/** Profile → shell family used for path rules (mirrors `shell::classify` in kekenik-core). */
export function cwdProfileKind(p: { kind: string; command: string }): CwdProfileKind {
  switch (p.kind) {
    case 'pwsh': case 'powershell': return 'powershell';
    case 'cmd': return 'cmd';
    case 'gitbash': return 'gitbash';
    case 'wsl': return 'wsl';
    default: break;
  }
  const stem = (p.command.replace(/\\/g, '/').split('/').pop() ?? '').replace(/\.exe$/i, '').toLowerCase();
  if (stem === 'pwsh' || stem === 'powershell') return 'powershell';
  if (stem === 'cmd') return 'cmd';
  if (stem === 'bash' || stem === 'sh') return 'gitbash';
  if (stem === 'wsl') return 'wsl';
  return 'other';
}

/** `-d Ubuntu` / `--distribution Ubuntu` of a WSL profile, if any. */
export function wslDistroOf(args: readonly string[]): string | undefined {
  const i = args.findIndex((a) => a === '-d' || a === '--distribution');
  return i >= 0 ? args[i + 1] : undefined;
}

const mkWsl = (path: string, distro?: string): ParsedCwd => (distro ? { path, kind: 'wsl', distro } : { path, kind: 'wsl' });
const decode = (s: string): string => { try { return decodeURIComponent(s); } catch { return s; } };
const isLocalHost = (h: string): boolean => h === '' || h === '.' || h.toLowerCase() === 'localhost';

function winPath(raw: string): string {
  let p = raw.replace(/^\\\\\?\\(UNC\\)?/i, (_m, unc: string | undefined) => (unc ? '\\\\' : '')).replace(/\//g, '\\');
  const unc = p.startsWith('\\\\');
  p = (unc ? '\\\\' : '') + p.slice(unc ? 2 : 0).replace(/\\{2,}/g, '\\');
  const drive = /^([A-Za-z]):(\\.*)?$/.exec(p);
  if (drive) {
    const rest = (drive[2] ?? '\\').replace(/\\+$/, '');
    return `${drive[1].toUpperCase()}:${rest || '\\'}`;
  }
  return p.length > 3 ? p.replace(/\\+$/, '') : p;
}

const posixPath = (p: string): string => p.replace(/\/{2,}/g, '/').replace(/(.)\/+$/, '$1');

/** Git Bash / MSYS: `/c/Users/me` → `C:\Users\me`. Paths outside a drive mount (`/usr/bin`) have no Windows equivalent. */
function fromMsys(p: string): ParsedCwd | null {
  const m = /^\/([A-Za-z])(\/.*)?$/.exec(p);
  return m ? { path: winPath(`${m[1]}:${m[2] ?? '/'}`), kind: 'win' } : null;
}

function wslUnc(p: string): ParsedCwd | null {
  const m = /^\\\\(?:wsl\.localhost|wsl\$)\\([^\\]+)(\\.*)?$/i.exec(p);
  if (!m) return null;
  const rest = (m[2] ?? '').replace(/\\/g, '/');
  return mkWsl(posixPath(rest || '/'), m[1]);
}

function fromPlain(s: string, ctx: CwdContext): ParsedCwd | null {
  if (/^([A-Za-z]:|\\\\|\/\/(?!\/))/.test(s) || s.startsWith('\\\\?\\')) {
    const w = winPath(s);
    return wslUnc(w) ?? { path: w, kind: 'win' };
  }
  if (s.startsWith('/')) {
    if (ctx.profileKind === 'gitbash') return fromMsys(posixPath(s));
    return mkWsl(posixPath(s), ctx.wslDistro);
  }
  return null;
}

function fromFileUrl(s: string, ctx: CwdContext): ParsedCwd | null {
  const m = /^file:\/\/([^/]*)(\/.*)?$/i.exec(s);
  if (!m) return null;
  const host = decode(m[1]);
  const path = decode(m[2] ?? '/');
  if (/^\/[A-Za-z]:(\/|$)/.test(path)) return { path: winPath(path.slice(1)), kind: 'win' };
  if (/^(wsl\.localhost|wsl\$)$/i.test(host)) {
    const seg = /^\/([^/]+)(\/.*)?$/.exec(path);
    return seg ? mkWsl(posixPath(seg[2] ?? '/'), seg[1]) : null;
  }
  if (ctx.profileKind === 'gitbash') return fromMsys(posixPath(path));
  if (isLocalHost(host)) return mkWsl(posixPath(path), ctx.wslDistro);
  if (ctx.profileKind === 'powershell' || ctx.profileKind === 'cmd') return { path: winPath(`\\\\${host}${path}`), kind: 'win' };
  return mkWsl(posixPath(path), ctx.wslDistro ?? host); // `file://Ubuntu/home/x`: the host is the distro name
}

/** Accepts a `file://` URL (OSC 7) or a plain path (OSC 9;9). Returns null for anything that is not a usable directory. */
export function normalizeCwd(raw: string, ctx: CwdContext = {}): ParsedCwd | null {
  const s = raw.trim().replace(/^"([\s\S]*)"$/, '$1').trim();
  if (!s) return null;
  if (/^file:\/\//i.test(s)) return fromFileUrl(s, ctx);
  if (s === '~' || s.startsWith('~/') || s.startsWith('~\\')) {
    if (ctx.profileKind === 'wsl') return mkWsl(s.replace(/\\/g, '/'), ctx.wslDistro);
    return ctx.home ? normalizeCwd(ctx.home + s.slice(1), ctx) : { path: s, kind: 'win' };
  }
  return fromPlain(s, ctx);
}

/** OSC 7 payload (`file://host/path`). */
export function parseOsc7(data: string, ctx?: CwdContext): ParsedCwd | null {
  return /^file:\/\//i.test(data.trim()) ? normalizeCwd(data, ctx) : null;
}

/** OSC 9 payload `9;<path>` (ConEmu / Windows Terminal "9;9"). Other OSC 9 flavours (notifications) return null. */
export function parseOsc99(data: string, ctx?: CwdContext): ParsedCwd | null {
  const m = /^9;([\s\S]+)$/.exec(data);
  return m ? normalizeCwd(m[1], ctx) : null;
}

export interface SpawnCwd { cwd?: string; note?: string }

/**
 * Directory a new session of `target` should start in when it is opened from a pane whose directory is `source`.
 * Windows → Windows and WSL → same-distro WSL pass the path through; Windows → WSL passes the Windows path
 * (`wsl.exe --cd` accepts it); WSL → Windows becomes a `\\wsl.localhost\<distro>\…` UNC path.
 */
export function resolveSpawnCwd(source: ParsedCwd | null, target: { kind: CwdProfileKind; name?: string; wslDistro?: string }): SpawnCwd {
  if (!source) return {};
  if (target.kind === 'wsl') {
    if (source.kind === 'wsl' && source.distro && target.wslDistro && source.distro.toLowerCase() !== target.wslDistro.toLowerCase()) {
      return { note: `${target.name ?? 'This profile'} runs another WSL distribution — opened in its home folder` };
    }
    return { cwd: source.path };
  }
  if (source.kind === 'win') return { cwd: source.path };
  const label = target.name ?? 'This shell';
  if (target.kind === 'cmd') return { note: `${label} cannot start in a WSL folder (UNC paths are not supported) — opened in your home folder` };
  if (target.kind === 'gitbash') return { note: `${label} cannot start in a WSL folder — opened in your home folder` };
  if (!source.distro) return { note: `${label} cannot reach that WSL folder — opened in your home folder` };
  return { cwd: `\\\\wsl.localhost\\${source.distro}${source.path.replace(/\//g, '\\')}` };
}

const HOME_RE = [/^([A-Za-z]:\\Users\\[^\\]+)(?=\\|$)/, /^(\/home\/[^/]+)(?=\/|$)/, /^(\/root)(?=\/|$)/, /^(\/Users\/[^/]+)(?=\/|$)/];

/** Last path segment for tab titles (`C:\Users\me\app` → `app`, home → `~`, drive root → `C:`). */
export function lastSegment(path: string): string {
  if (path === '~' || HOME_RE.some((r) => r.exec(path)?.[1] === path.replace(/[\\/]+$/, ''))) return '~';
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** Compact breadcrumb for the status bar: home → `~`, long paths get a middle ellipsis (`C:\…\src\app`). */
export function compactPath(path: string, maxSegments = 4): string {
  const sep = path.includes('\\') ? '\\' : '/';
  let p = path;
  for (const r of HOME_RE) {
    const m = r.exec(p);
    if (m) { p = `~${p.slice(m[1].length)}`; break; }
  }
  const lead = p.startsWith('\\\\') ? '\\\\' : p.startsWith('/') ? '/' : '';
  const parts = p.slice(lead.length).split(/[\\/]+/).filter(Boolean);
  if (parts.length <= maxSegments) return lead + parts.join(sep) || p;
  return `${lead}${parts[0]}${sep}…${sep}${parts.slice(-2).join(sep)}`;
}
