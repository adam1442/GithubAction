/** Turns dropped Windows paths into text for the shell of the pane they were dropped on. Pure, unit-testable. */
export type ShellFlavor = 'powershell' | 'cmd' | 'gitbash' | 'wsl' | 'posix';

export function flavorOf(kind: string, command: string): ShellFlavor {
  if (kind === 'pwsh' || kind === 'powershell') return 'powershell';
  if (kind === 'cmd') return 'cmd';
  if (kind === 'gitbash') return 'gitbash';
  if (kind === 'wsl') return 'wsl';
  const stem = command.replace(/\\/g, '/').split('/').pop()?.toLowerCase().replace(/\.exe$/, '') ?? '';
  if (stem === 'pwsh' || stem === 'powershell') return 'powershell';
  if (stem === 'cmd') return 'cmd';
  if (stem === 'bash' || stem === 'sh' || stem === 'zsh') return 'posix';
  return 'posix';
}

/** `C:\x\y` → `/mnt/c/x/y` (WSL) or `/c/x/y` (Git Bash); `\\wsl$\Distro\home\me` → `/home/me`. */
export function toPosixPath(path: string, driveRoot: '/mnt/' | '/'): string {
  const wsl = /^\\\\wsl(?:\$|\.localhost)\\[^\\]+(.*)$/i.exec(path);
  if (wsl) return wsl[1].replace(/\\/g, '/') || '/';
  const drive = /^([a-zA-Z]):[\\/]?(.*)$/.exec(path);
  if (drive) return `${driveRoot}${drive[1].toLowerCase()}/${drive[2].replace(/\\/g, '/')}`.replace(/\/$/, '') || '/';
  return path.replace(/\\/g, '/');
}

export function quotePath(path: string, flavor: ShellFlavor): string {
  switch (flavor) {
    case 'powershell': return `'${path.replace(/'/g, "''")}'`;
    case 'cmd': return `"${path}"`;
    case 'wsl': return `'${toPosixPath(path, '/mnt/').replace(/'/g, `'\\''`)}'`;
    case 'gitbash': return `'${toPosixPath(path, '/').replace(/'/g, `'\\''`)}'`;
    default: return `'${path.replace(/'/g, `'\\''`)}'`;
  }
}

/** Quoted, space separated paths with a trailing space. `cdFolder` (one folder, idle prompt) produces a `cd` line without Enter. */
export function formatDrop(paths: string[], flavor: ShellFlavor, cdFolder: boolean): string {
  if (!paths.length) return '';
  if (cdFolder && paths.length === 1) {
    return flavor === 'cmd' ? `cd /d ${quotePath(paths[0], flavor)}` : `cd ${quotePath(paths[0], flavor)}`;
  }
  return `${paths.map((p) => quotePath(p, flavor)).join(' ')} `;
}
