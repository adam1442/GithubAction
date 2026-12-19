/**
 * Immutable binary pane tree. A `split` has two children `a` (left/top) and `b` (right/bottom) and a ratio (share of `a`).
 * `row` = children side by side ("split right"), `col` = stacked ("split down"). All functions are pure and keep
 * structural sharing: untouched subtrees are returned by reference.
 */
export type Dir = 'row' | 'col';
export type Direction = 'left' | 'right' | 'up' | 'down';
export type Edge = 'left' | 'right' | 'top' | 'bottom';

export interface Leaf { type: 'leaf'; id: string; profileId: string; cwd?: string; title?: string }
export interface Split { type: 'split'; id: string; dir: Dir; ratio: number; a: Node; b: Node }
export type Node = Leaf | Split;
export interface Rect { x: number; y: number; w: number; h: number }
export interface Layout { leaves: Map<string, Rect>; splits: Map<string, { rect: Rect; node: Split }> }

export const UNIT: Rect = { x: 0, y: 0, w: 1, h: 1 };
export const MIN_RATIO = 0.05;
const EPS = 1e-6;
const MAX_DEPTH = 16;

let seq = 0;
export function uid(prefix: string): string {
  seq = (seq + 1) % 1679616;
  return `${prefix}${Date.now().toString(36)}${seq.toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
}

export function makeLeaf(profileId: string, extra: { cwd?: string; title?: string } = {}): Leaf {
  return { type: 'leaf', id: uid('p'), profileId, ...extra };
}

export const clampRatio = (r: number): number => Math.min(1 - MIN_RATIO, Math.max(MIN_RATIO, Number.isFinite(r) ? r : 0.5));

export function leaves(n: Node, out: Leaf[] = []): Leaf[] {
  if (n.type === 'leaf') out.push(n);
  else { leaves(n.a, out); leaves(n.b, out); }
  return out;
}

export function findLeaf(n: Node, id: string): Leaf | null {
  if (n.type === 'leaf') return n.id === id ? n : null;
  return findLeaf(n.a, id) ?? findLeaf(n.b, id);
}

export function findSplit(n: Node, id: string): Split | null {
  if (n.type === 'leaf') return null;
  return n.id === id ? n : findSplit(n.a, id) ?? findSplit(n.b, id);
}

/** Parent split of the node with `id` (null for the root or when absent). */
export function parentOf(n: Node, id: string, parent: Split | null = null): Split | null {
  if (n.id === id) return parent;
  if (n.type === 'leaf') return null;
  return parentOf(n.a, id, n) ?? parentOf(n.b, id, n);
}

function mapNode(n: Node, id: string, fn: (n: Node) => Node): Node {
  if (n.id === id) return fn(n);
  if (n.type === 'leaf') return n;
  const a = mapNode(n.a, id, fn);
  const b = mapNode(n.b, id, fn);
  return a === n.a && b === n.b ? n : { ...n, a, b };
}

export function mapLeaf(n: Node, id: string, fn: (l: Leaf) => Leaf): Node {
  return mapNode(n, id, (x) => (x.type === 'leaf' ? fn(x) : x));
}

/** Replace leaf `targetId` by a split holding the target and `fresh`. `after` puts `fresh` right/below. */
export function split(root: Node, targetId: string, dir: Dir, fresh: Leaf, after = true): Node {
  if (!findLeaf(root, targetId)) return root;
  return mapNode(root, targetId, (t) => ({ type: 'split', id: uid('s'), dir, ratio: 0.5, a: after ? t : fresh, b: after ? fresh : t }));
}

/** Remove a leaf; its sibling takes the parent's place. Returns null when the last leaf is closed. */
export function close(root: Node, id: string): Node | null {
  if (!findLeaf(root, id)) return root;
  if (root.type === 'leaf') return null;
  const rec = (n: Node): Node => {
    if (n.type === 'leaf') return n;
    if (n.a.id === id) return n.b;
    if (n.b.id === id) return n.a;
    const a = rec(n.a);
    const b = rec(n.b);
    return a === n.a && b === n.b ? n : { ...n, a, b };
  };
  return rec(root);
}

export function resize(root: Node, splitId: string, ratio: number): Node {
  return mapNode(root, splitId, (n) => (n.type === 'split' && Math.abs(n.ratio - clampRatio(ratio)) > EPS ? { ...n, ratio: clampRatio(ratio) } : n));
}

function ancestors(n: Node, id: string, path: { split: Split; side: 'a' | 'b' }[] = []): { split: Split; side: 'a' | 'b' }[] | null {
  if (n.id === id) return path.slice().reverse(); // nearest ancestor first
  if (n.type === 'leaf') return null;
  return ancestors(n.a, id, [...path, { split: n, side: 'a' }]) ?? ancestors(n.b, id, [...path, { split: n, side: 'b' }]);
}

/** Keyboard resize: moves the pane edge facing `direction` (falls back to the opposite edge for edge panes). */
export function resizeLeaf(root: Node, leafId: string, direction: Direction, delta = 0.05): Node {
  const axis: Dir = direction === 'left' || direction === 'right' ? 'row' : 'col';
  const grow = direction === 'right' || direction === 'down';
  const chain = (ancestors(root, leafId) ?? []).filter((c) => c.split.dir === axis);
  const pick = chain.find((c) => c.side === (grow ? 'a' : 'b')) ?? chain[0];
  if (!pick) return root;
  return resize(root, pick.split.id, pick.split.ratio + (grow ? delta : -delta));
}

/** Exchange the positions of two leaves. */
export function swap(root: Node, aId: string, bId: string): Node {
  const A = findLeaf(root, aId);
  const B = findLeaf(root, bId);
  if (!A || !B || aId === bId) return root;
  const rec = (n: Node): Node => {
    if (n.id === aId) return B;
    if (n.id === bId) return A;
    if (n.type === 'leaf') return n;
    return { ...n, a: rec(n.a), b: rec(n.b) };
  };
  return rec(root);
}

/** Move leaf `srcId` to the given edge of leaf `targetId` (re-split). */
export function move(root: Node, srcId: string, targetId: string, edge: Edge): Node {
  const src = findLeaf(root, srcId);
  if (!src || srcId === targetId || !findLeaf(root, targetId)) return root;
  const rest = close(root, srcId);
  if (!rest) return root;
  return split(rest, targetId, edge === 'left' || edge === 'right' ? 'row' : 'col', src, edge === 'right' || edge === 'bottom');
}

export function layout(root: Node, rect: Rect = UNIT): Layout {
  const out: Layout = { leaves: new Map(), splits: new Map() };
  const walk = (n: Node, r: Rect): void => {
    if (n.type === 'leaf') { out.leaves.set(n.id, r); return; }
    out.splits.set(n.id, { rect: r, node: n });
    if (n.dir === 'row') {
      const w = r.w * n.ratio;
      walk(n.a, { ...r, w });
      walk(n.b, { x: r.x + w, y: r.y, w: r.w - w, h: r.h });
    } else {
      const h = r.h * n.ratio;
      walk(n.a, { ...r, h });
      walk(n.b, { x: r.x, y: r.y + h, w: r.w, h: r.h - h });
    }
  };
  walk(root, rect);
  return out;
}

/** Spatial neighbour: nearest leaf beyond the edge facing `dir` with overlapping extent (largest overlap wins ties). */
export function neighbor(root: Node, id: string, dir: Direction): string | null {
  const rects = layout(root).leaves;
  const r = rects.get(id);
  if (!r) return null;
  let best: { id: string; gap: number; overlap: number } | null = null;
  for (const [cid, c] of rects) {
    if (cid === id) continue;
    const ox = Math.min(r.x + r.w, c.x + c.w) - Math.max(r.x, c.x);
    const oy = Math.min(r.y + r.h, c.y + c.h) - Math.max(r.y, c.y);
    const gap = dir === 'right' ? c.x - (r.x + r.w) : dir === 'left' ? r.x - (c.x + c.w) : dir === 'down' ? c.y - (r.y + r.h) : r.y - (c.y + c.h);
    const overlap = dir === 'left' || dir === 'right' ? oy : ox;
    if (gap < -EPS || overlap <= EPS) continue;
    if (!best || gap < best.gap - EPS || (Math.abs(gap - best.gap) <= EPS && overlap > best.overlap + EPS)) best = { id: cid, gap, overlap };
  }
  return best?.id ?? null;
}

export function autoDir(width: number, height: number): Dir {
  return width > height * 1.1 ? 'row' : 'col';
}

/** Give every leaf an equal share of space. */
export function equalize(n: Node): Node {
  if (n.type === 'leaf') return n;
  const ca = leaves(n.a).length;
  const cb = leaves(n.b).length;
  return { ...n, ratio: ca / (ca + cb), a: equalize(n.a), b: equalize(n.b) };
}

/** Deep copy with fresh ids; `idMap` maps old → new ids (used by "Duplicate tab"). */
export function cloneTree(n: Node, idMap: Map<string, string> = new Map()): { root: Node; idMap: Map<string, string> } {
  const rec = (x: Node): Node => {
    const id = uid(x.type === 'leaf' ? 'p' : 's');
    idMap.set(x.id, id);
    return x.type === 'leaf' ? { ...x, id } : { ...x, id, a: rec(x.a), b: rec(x.b) };
  };
  return { root: rec(n), idMap };
}

export function serialize(root: Node): Node {
  return JSON.parse(JSON.stringify(root)) as Node;
}

/** Validating parser. `resolveProfile` maps a stored profile id to a usable one (or null to drop the leaf's profile → fallback). */
export function deserialize(raw: unknown, resolveProfile: (id: string) => string): Node | null {
  const seen = new Set<string>();
  const freshId = (id: unknown, prefix: string): string => {
    const s = typeof id === 'string' && id && !seen.has(id) ? id : uid(prefix);
    seen.add(s);
    return s;
  };
  const rec = (v: unknown, depth: number): Node | null => {
    if (!v || typeof v !== 'object' || depth > MAX_DEPTH) return null;
    const o = v as Record<string, unknown>;
    if (o.type === 'leaf') {
      const leaf: Leaf = { type: 'leaf', id: freshId(o.id, 'p'), profileId: resolveProfile(typeof o.profileId === 'string' ? o.profileId : '') };
      if (typeof o.cwd === 'string') leaf.cwd = o.cwd;
      if (typeof o.title === 'string') leaf.title = o.title.slice(0, 200);
      return leaf;
    }
    if (o.type === 'split' && (o.dir === 'row' || o.dir === 'col')) {
      const id = freshId(o.id, 's');
      const a = rec(o.a, depth + 1);
      const b = rec(o.b, depth + 1);
      if (!a || !b) return a ?? b;
      return { type: 'split', id, dir: o.dir, ratio: clampRatio(typeof o.ratio === 'number' ? o.ratio : 0.5), a, b };
    }
    return null;
  };
  return rec(raw, 0);
}
