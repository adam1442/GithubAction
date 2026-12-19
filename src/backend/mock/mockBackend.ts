import { fromWinPath } from './winPath';
import { createStorageAdapter } from '../storage';
import type { Backend, ProfileDef } from '../types';
import { gitBranches, gitCheckout, gitCommit, gitDiff, gitLog, gitShow, gitStage, gitStatus, gitUnstage, repoRootFor, REPO_ROOT } from './fakeGit';

const needRepo = (cwd: string): void => { if (!repoRootFor(fromWinPath(cwd))) throw new Error('Not a git repository'); };
import { MockPty } from './mockPty';
import { mockWindow } from './mockWindow';

export const PROFILES: ProfileDef[] = [
  { id: 'pwsh', name: 'PowerShell 7', kind: 'pwsh', command: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe', args: ['-NoLogo'], icon: 'terminal', color: '#6ea8ff', detected: true },
  { id: 'powershell', name: 'Windows PowerShell', kind: 'powershell', command: 'C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe', args: ['-NoLogo'], icon: 'terminal', color: '#5ce1e6', detected: true },
  { id: 'cmd', name: 'Command Prompt', kind: 'cmd', command: 'C:\\Windows\\System32\\cmd.exe', args: [], icon: 'terminalSquare', color: '#c9d1ef', detected: true },
  { id: 'gitbash', name: 'Git Bash', kind: 'gitbash', command: 'C:\\Program Files\\Git\\bin\\bash.exe', args: ['--login', '-i'], icon: 'gitBranch', color: '#ff9a62', detected: true },
  { id: 'wsl-ubuntu', name: 'Ubuntu (WSL)', kind: 'wsl', command: 'C:\\Windows\\System32\\wsl.exe', args: ['-d', 'Ubuntu'], icon: 'server', color: '#ff7ac6', detected: true },
];

export function createMockBackend(): Backend {
  const storage = createStorageAdapter();
  let lastCopied = '';
  return {
    kind: 'mock',
    platform: 'web',
    async listProfiles() { return PROFILES; },
    async spawn(o) {
      const profile = o.profile ?? PROFILES.find((p) => p.id === o.profileId) ?? PROFILES[0];
      if (profile.kind === 'custom' && /(^|[\\/])(missing|nonexistent|does-not-exist)(\.exe)?$/i.test(profile.command.trim())) {
        throw new Error(`Could not start "${profile.command}": The system cannot find the file specified. (os error 2)`);
      }
      return new MockPty(profile, o.cols, o.rows, o.cwd ?? REPO_ROOT);
    },
    git: {
      async status(cwd, opts) { return gitStatus(fromWinPath(cwd), opts); },
      async branches(cwd) { needRepo(cwd); return gitBranches(); },
      async log(cwd, limit, opts) { needRepo(cwd); return gitLog(limit, opts?.all); },
      async diff(cwd, path, staged, opts) { needRepo(cwd); return gitDiff(path, staged, { context: opts?.context }); },
      async stage(cwd, paths) { needRepo(cwd); const missing = gitStage(paths); if (missing.length) throw new Error(`pathspec '${missing[0]}' did not match any files`); },
      async unstage(cwd, paths) { needRepo(cwd); gitUnstage(paths); },
      async commit(cwd, message, amend) { needRepo(cwd); gitCommit(message, amend); },
      async checkout(cwd, ref, opts) { needRepo(cwd); gitCheckout(ref, opts?.create); },
      async show(cwd, hash) { needRepo(cwd); return gitShow(hash); },
    },
    storage,
    clipboard: {
      async readText() {
        try { return await navigator.clipboard.readText(); } catch { return lastCopied; }
      },
      async writeText(t) {
        lastCopied = t;
        try { await navigator.clipboard.writeText(t); } catch { /* blocked: the in-memory copy still serves paste */ }
      },
    },
    window: mockWindow,
    system: {
      async openExternal(url) { window.open(url, '_blank', 'noopener,noreferrer'); },
      async appVersion() { return '0.1.0'; },
      async dataDir() { return null; },
      explorerIntegration: { supported: false, async status() { return false; }, async set() { /* Windows only */ } },
      onOpenRequest() { return () => undefined; },
    },
  };
}
