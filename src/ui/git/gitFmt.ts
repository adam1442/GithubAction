/** Small pure helpers shared by the Git UI. */
export function relTime(iso: string, now = Date.now()): string {
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return '';
  const s = Math.max(0, Math.round((now - t) / 1000));
  if (s < 45) return 'just now';
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.round(h / 24);
  if (d < 14) return `${d} d ago`;
  return new Date(t).toLocaleDateString('en', { month: 'short', day: 'numeric' });
}

export const initials = (name: string): string => {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  return ((parts[0]?.[0] ?? '?') + (parts.length > 1 ? parts[parts.length - 1][0] : '')).toUpperCase();
};

const AVATAR = ['--accent', '--accent-2', '--accent-3', '--success', '--warn', '--info'];
export function avatarColor(name: string): string {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0;
  return `var(${AVATAR[h % AVATAR.length]})`;
}

export function splitPath(path: string): { name: string; dir: string } {
  const i = path.lastIndexOf('/');
  return i < 0 ? { name: path, dir: '' } : { name: path.slice(i + 1), dir: path.slice(0, i + 1) };
}

export const repoName = (root: string): string => root.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || root;

/** Subsequence fuzzy match. Returns matched indices (for highlighting) or null. Prefers matches at word starts. */
export function fuzzy(query: string, text: string): { score: number; idx: number[] } | null {
  if (!query) return { score: 0, idx: [] };
  const q = query.toLowerCase();
  const t = text.toLowerCase();
  const idx: number[] = [];
  let score = 0;
  let from = 0;
  for (const ch of q) {
    const at = t.indexOf(ch, from);
    if (at < 0) return null;
    const boundary = at === 0 || '/-_. '.includes(t[at - 1]);
    score += (boundary ? 6 : 1) + (idx.length && at === idx[idx.length - 1] + 1 ? 4 : 0) - Math.min(at - from, 4) * 0.2;
    idx.push(at);
    from = at + 1;
  }
  return { score: score - text.length * 0.01, idx };
}

export const STATUS_LETTER: Record<string, string> = { modified: 'M', added: 'A', deleted: 'D', renamed: 'R', untracked: 'U', conflicted: '!', typechange: 'T' };
