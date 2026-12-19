/** In-memory fake git repository. Powers both the `git` shell command and `backend.git.*` (they share this state). */
import type { GitBranchInfo, GitFileChange, GitLogEntry, GitStatus } from '../types';
import { HOME } from './fakeFs';
import { unifiedDiff } from './fakeDiff';
import { EDITABLE, seedFiles, type FileSeed } from './fakeFiles';

export const REPO_ROOT = `${HOME}/projects/kekenik-terminal`;
const ME = { name: 'Kekenik', email: 'hello@kekenik.dev' };

interface Commit { hash: string; parents: string[]; name: string; email: string; date: string; subject: string }

// ───────── history (newest first; a commit always appears before its parents)
const PEOPLE: Record<string, [string, string]> = {
  k: [ME.name, ME.email], s: ['Sara Moradi', 'sara@kekenik.dev'], r: ['Reza Karimi', 'reza@kekenik.dev'], n: ['Nima Ahmadi', 'nima@kekenik.dev'],
};
const DAG = `f5|f4|s|palette: show shortcut hints in the footer
m1|m2|k|Add WebGL renderer with context-loss fallback
m2|m3|k|Tune Midnight theme contrast
m3|m4,p3|k|Merge branch 'fix/persian-shaping'
f4|f3|s|palette: group results by category
p3|p2|n|persian: cache shaped rows between renders
m4|m5|k|Introduce backend abstraction layer
f3|f2|s|palette: fuzzy matcher with highlight ranges
p2|p1|n|persian: fix lam-alef width in the overlay
f2|f1|s|palette: modal shell and focus trap
f1|m5|s|palette: register commands from the registry
p1|m6|n|persian: reproduce clipped joiners in tests
m5|m6|k|Fake shell: history and tab completion
m6|m7|k|Design tokens for Midnight Aurora
m7|m8,s3|k|Merge pull request #12 from kekenik/feat/settings-ui
s3|s2|r|settings: searchable rows
s2|s1|r|settings: theme picker with live preview
m8|m9|k|Custom titlebar with window controls
s1|m9|r|settings: scaffold dialog
m9|m10|k|Split panes with draggable gutters
m10|m11,h1|k|Merge branch 'hotfix/tab-overflow'
h1|m12|r|tabs: fix overflow scroll arrows
m11|m12|k|Tab reordering with pointer events
m12|m13|k|Bundle JetBrains Mono and Vazirmatn
m13|m14|k|Session restore for tabs and panes
m14|m15|k|Profiles: detect installed shells
m15|m16|k|Status bar skeleton
m16|m17|k|Window chrome and shadows
m17|m18|k|Persist settings through the storage adapter
m18|m19|k|Add the command registry
m19|m20|k|Fake filesystem for the mock shell
m20|m21|k|ConPTY flow-control contract
m21|m22|k|Define the backend contract
m22|m23|k|Pane tree reducers
m23|m24|k|Keyboard shortcut matcher
m24|m25|k|Toast component
m25|m26|k|Base stylesheet and tokens
m26|m27|k|Scaffold Vite + TypeScript project
m27|m28|k|Add .gitignore and licence
m28||k|Initial commit`;

const hashOf = (id: string): string => {
  let h = 2166136261 >>> 0;
  let out = '';
  for (let r = 0; out.length < 40; r++) {
    for (const ch of id + r) { h ^= ch.charCodeAt(0); h = Math.imul(h, 16777619) >>> 0; }
    out += h.toString(16).padStart(8, '0');
  }
  return out.slice(0, 40);
};

const GAPS = [1, 3, 2, 7, 5, 26, 4, 11, 3, 30, 6, 2];
let commits: Commit[] = ((): Commit[] => {
  let hrs = 1.5;
  return DAG.split('\n').map((row, i) => {
    const [id, parents, who, subject] = row.split('|');
    hrs += GAPS[i % GAPS.length] * (i > 12 ? 3 : 1);
    const [name, email] = PEOPLE[who];
    return { hash: hashOf(id), parents: parents ? parents.split(',').map(hashOf) : [], name, email, date: new Date(Date.now() - hrs * 3600_000).toISOString(), subject };
  });
})();

const heads: Record<string, string> = { main: hashOf('m1'), 'feat/command-palette': hashOf('f4'), 'fix/persian-shaping': hashOf('p3') };
const remotes: Record<string, string> = {
  'origin/main': hashOf('m3'), 'origin/feat/command-palette': hashOf('f5'), 'origin/fix/persian-shaping': hashOf('p3'), 'origin/release/0.1': hashOf('m9'),
};
const tags: Record<string, string> = { 'v0.2.0': hashOf('m4'), 'v0.1.0': hashOf('m9') };
let headBranch: string | null = 'main';
let detachedAt = '';
let operation: 'merge' | null = 'merge';
let mergeFrom = hashOf('f4');
let stashCount = 1;
let files: FileSeed[] = seedFiles();

const byHash = (h: string): Commit | undefined => commits.find((c) => c.hash === h);
const tip = (): string => (headBranch ? heads[headBranch] : detachedAt);

function reach(from: string): Set<string> {
  const seen = new Set<string>();
  const stack = [from];
  while (stack.length) {
    const h = stack.pop() as string;
    if (seen.has(h)) continue;
    seen.add(h);
    const c = byHash(h);
    if (c) stack.push(...c.parents);
  }
  return seen;
}

function aheadBehind(local: string, remote: string | undefined): { ahead: number; behind: number } {
  if (!remote) return { ahead: 0, behind: 0 };
  const l = reach(local);
  const r = reach(remote);
  let ahead = 0;
  let behind = 0;
  l.forEach((h) => { if (!r.has(h)) ahead++; });
  r.forEach((h) => { if (!l.has(h)) behind++; });
  return { ahead, behind };
}

// ───────── working tree
const letters = (f: FileSeed): { x: string; y: string } => {
  if (f.conflict) return { x: 'U', y: 'U' };
  if (f.head === null && f.index === null) return { x: '?', y: '?' };
  const x = f.head === null ? 'A' : f.index === null ? 'D' : f.head !== f.index ? 'M' : ' ';
  const y = f.index === null ? ' ' : f.work === null ? 'D' : f.work !== f.index ? 'M' : ' ';
  return { x, y };
};

const kindOf = (code: string): GitFileChange['kind'] =>
  ({ M: 'modified', A: 'added', D: 'deleted', R: 'renamed', '?': 'untracked', U: 'conflicted', T: 'typechange' } as const)[code as 'M'] ?? 'modified';

export const repoRootFor = (cwd: string): string | null =>
  cwd === REPO_ROOT || cwd.startsWith(REPO_ROOT + '/') ? REPO_ROOT : null;

export interface MockStatusOptions { untracked?: 'normal' | 'all' | 'no'; limit?: number }

export function gitStatus(cwd: string, opts: MockStatusOptions = {}): GitStatus | null {
  if (!repoRootFor(cwd)) return null;
  const sorted = [...files].sort((a, b) => a.path.localeCompare(b.path));
  const make = (f: FileSeed, code: string): GitFileChange => ({ path: f.path, index: letters(f).x, worktree: letters(f).y, kind: kindOf(code) });
  const out: GitStatus = {
    root: REPO_ROOT, branch: headBranch, detached: !headBranch, ahead: 0, behind: 0, stashCount,
    staged: [], unstaged: [], untracked: [], conflicted: [],
  };
  if (headBranch) {
    const up = remotes[`origin/${headBranch}`] ? `origin/${headBranch}` : undefined;
    out.upstream = up;
    Object.assign(out, aheadBehind(heads[headBranch], up ? remotes[up] : undefined));
  } else out.head = detachedAt.slice(0, 7);
  if (operation) out.operation = operation;
  let budget = opts.limit ?? Infinity;
  let skipped = 0;
  const push = (list: GitFileChange[], c: GitFileChange) => { if (budget > 0) { list.push(c); budget--; } else skipped++; };
  for (const f of sorted) {
    const { x, y } = letters(f);
    if (f.conflict) push(out.conflicted, make(f, 'U'));
    else if (x === '?') { if (opts.untracked !== 'no') push(out.untracked, make(f, '?')); }
    else {
      if (x !== ' ') push(out.staged, make(f, x));
      if (y !== ' ') push(out.unstaged, make(f, y));
    }
  }
  if (skipped) out.truncated = skipped;
  return out;
}

export function gitBranches(): GitBranchInfo[] {
  const local = Object.keys(heads).map((name): GitBranchInfo => {
    const up = remotes[`origin/${name}`] ? `origin/${name}` : undefined;
    return { name, current: name === headBranch, remote: false, upstream: up, subject: byHash(heads[name])?.subject, ...aheadBehind(heads[name], up ? remotes[up] : undefined) };
  });
  const remote = Object.keys(remotes).map((name): GitBranchInfo => ({ name, current: false, remote: true, subject: byHash(remotes[name])?.subject }));
  return [...local, ...remote];
}

export function gitLog(limit: number, all = false): GitLogEntry[] {
  const refs = new Map<string, string[]>();
  const add = (h: string, label: string) => refs.set(h, [...(refs.get(h) ?? []), label]);
  if (headBranch) add(heads[headBranch], `HEAD -> ${headBranch}`); else add(detachedAt, 'HEAD');
  for (const [n, h] of Object.entries(heads)) if (n !== headBranch) add(h, n);
  for (const [n, h] of Object.entries(remotes)) add(h, n);
  for (const [n, h] of Object.entries(tags)) add(h, `tag: ${n}`);
  const visible = all ? null : reach(tip());
  return commits
    .filter((c) => !visible || visible.has(c.hash))
    .slice(0, limit)
    .map((c) => ({ hash: c.hash, short: c.hash.slice(0, 7), parents: c.parents, refs: refs.get(c.hash) ?? [], author: c.name, email: c.email, date: c.date, subject: c.subject }));
}

// ───────── diffs
export function gitDiff(path?: string, staged = false, opts: { untracked?: boolean; context?: number } = {}): string {
  const ctx = opts.context ?? 3;
  const sorted = [...files].filter((f) => !path || f.path === path).sort((a, b) => a.path.localeCompare(b.path));
  const out: string[] = [];
  for (const f of sorted) {
    const { x } = letters(f);
    if (staged) { if (!f.conflict && x !== ' ' && x !== '?') out.push(unifiedDiff(f.path, f.head, f.index, ctx)); }
    else if (x === '?') { if (path && opts.untracked !== false) out.push(unifiedDiff(f.path, null, f.work, ctx)); }
    else out.push(unifiedDiff(f.path, f.index, f.work, ctx));
  }
  return out.join('');
}

/** Deterministic synthetic patch for a history commit (merges show nothing, like `git show --format=`). */
export function gitShow(ref: string): string {
  const c = commits.find((x) => x.hash.startsWith(ref));
  if (!c) throw new Error(`bad object ${ref}`);
  if (c.parents.length > 1) return '';
  const seed = parseInt(c.hash.slice(0, 6), 16);
  const out: string[] = [];
  const count = 1 + (seed % 3);
  for (let k = 0; k < count; k++) {
    const file = EDITABLE[(seed + k * 3) % EDITABLE.length];
    const ls = file.text.replace(/\n$/, '').split('\n');
    const at = ((seed >> (k + 1)) + k * 5) % ls.length;
    const mode = (seed + k) % 3;
    const next = [...ls];
    if (mode === 0) next.splice(at, 0, `// ${c.subject.slice(0, 40)}`);
    else if (mode === 1 && ls.length > 6) next.splice(at, 1);
    else next[at] = `${ls[at]} // ${c.hash.slice(0, 5)}`;
    out.push(unifiedDiff(file.path, file.text, next.join('\n') + '\n'));
  }
  return out.join('');
}

// ───────── mutations
const matches = (f: FileSeed, p: string): boolean => p === '.' || f.path === p || f.path.startsWith(p.replace(/\/?$/, '/'));

/** Returns pathspecs that matched nothing. */
export function gitStage(paths: string[]): string[] {
  const missing: string[] = [];
  for (const p of paths) {
    const hit = files.filter((f) => matches(f, p));
    if (!hit.length) missing.push(p);
    for (const f of hit) { f.conflict = false; f.index = f.work; }
  }
  return missing;
}

/** `git commit -a`: stage modifications/deletions of tracked files only. */
export function gitStageTracked(): void {
  for (const f of files) if (!f.conflict && (f.head !== null || f.index !== null)) f.index = f.work;
}

export function gitUnstage(paths: string[]): void {
  for (const p of paths) for (const f of files.filter((x) => matches(x, p) && !x.conflict && letters(x).x !== '?')) f.index = f.head;
}

export function gitCommit(message: string, amend = false): { hash: string; files: number } {
  if (files.some((f) => f.conflict)) throw new Error('Committing is not possible because you have unmerged files.');
  const staged = files.filter((f) => { const x = letters(f).x; return x !== ' ' && x !== '?'; });
  if (!staged.length && !amend && !operation) throw new Error('nothing to commit');
  const old = byHash(tip());
  const parents = amend ? [...(old?.parents ?? [])] : operation === 'merge' ? [tip(), mergeFrom] : [tip()];
  const hash = hashOf(`${message}${Date.now()}${Math.random()}`);
  if (amend && old) commits = commits.filter((c) => c !== old);
  commits.unshift({ hash, parents, name: ME.name, email: ME.email, date: new Date().toISOString(), subject: message.split('\n')[0] });
  if (headBranch) heads[headBranch] = hash; else detachedAt = hash;
  for (const f of files) if (f.index !== f.head) f.head = f.index;
  files = files.filter((f) => f.head !== null || f.index !== null || f.work !== null);
  operation = null;
  return { hash: hash.slice(0, 7), files: staged.length };
}

/** Returns 'switched' | 'created' | 'detached'; throws when the ref is unknown and create is false. */
export function gitCheckout(ref: string, create = false): 'switched' | 'created' | 'detached' {
  if (create) {
    if (heads[ref]) throw new Error(`a branch named '${ref}' already exists`);
    heads[ref] = tip();
    headBranch = ref;
    return 'created';
  }
  if (heads[ref]) { headBranch = ref; return 'switched'; }
  const remote = remotes[ref] ? ref : remotes[`origin/${ref}`] ? `origin/${ref}` : null;
  if (remote) {
    const local = remote.replace(/^origin\//, '');
    heads[local] = remotes[remote];
    headBranch = local;
    return 'created';
  }
  const hit = commits.find((c) => c.hash.startsWith(ref)) ?? (tags[ref] ? byHash(tags[ref]) : undefined);
  if (hit && ref.length >= 4) { headBranch = null; detachedAt = hit.hash; return 'detached'; }
  throw new Error(`pathspec '${ref}' did not match any file(s) known to git`);
}

export function gitPush(): string {
  const b = headBranch;
  if (!b) throw new Error('You are not currently on a branch.');
  const created = !remotes[`origin/${b}`];
  remotes[`origin/${b}`] = heads[b];
  return created ? 'new' : 'updated';
}

export function gitPull(): 'up-to-date' | 'fast-forward' | 'merge' {
  const b = headBranch;
  const r = b ? remotes[`origin/${b}`] : undefined;
  if (!b || !r) return 'up-to-date';
  const { ahead, behind } = aheadBehind(heads[b], r);
  if (!behind) return 'up-to-date';
  if (!ahead) { heads[b] = r; return 'fast-forward'; }
  const hash = hashOf(`pull${Date.now()}`);
  commits.unshift({ hash, parents: [heads[b], r], name: ME.name, email: ME.email, date: new Date().toISOString(), subject: `Merge branch 'origin/${b}' into ${b}` });
  heads[b] = hash;
  return 'merge';
}

export function gitMergeAbort(): boolean {
  if (!operation) return false;
  for (const f of files.filter((x) => x.conflict)) { f.conflict = false; f.index = f.head; f.work = f.head; }
  operation = null;
  return true;
}

export const gitOperation = (): string | null => operation;
export const gitMergeSource = (): string => Object.keys(heads).find((n) => heads[n] === mergeFrom) ?? 'feat/command-palette';
export const gitStashCount = (): number => stashCount;

export function gitSummary(cwd: string): { branch: string; staged: number; modified: number; untracked: number; conflicted: number; ahead: number; behind: number; detached: boolean } | null {
  const s = gitStatus(cwd);
  return s ? { branch: s.branch ?? s.head ?? 'HEAD', staged: s.staged.length, modified: s.unstaged.length, untracked: s.untracked.length, conflicted: s.conflicted.length, ahead: s.ahead, behind: s.behind, detached: s.detached } : null;
}
