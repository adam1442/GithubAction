// Run with: npx tsx scripts/selfcheck.ts
import assert from 'node:assert/strict';
import { close, cloneTree, deserialize, findLeaf, layout, leaves, makeLeaf, move, neighbor, resize, resizeLeaf, serialize, split, swap, type Node } from '../src/layout/paneTree';
import { addTab, closePane, closeTab, createTab, moveTab, parseWorkspace, splitPane, toFile } from '../src/layout/workspace';

let passed = 0;
const check = (name: string, fn: () => void): void => { fn(); passed++; process.stdout.write(`  ok  ${name}\n`); };
const ids = (n: Node): string[] => leaves(n).map((l) => l.id);

const A = makeLeaf('pwsh');
const B = makeLeaf('cmd');
const C = makeLeaf('wsl');
const D = makeLeaf('gitbash');

check('split places the new leaf after/before the target', () => {
  const r = split(A, A.id, 'row', B);
  assert.deepEqual(ids(r), [A.id, B.id]);
  assert.deepEqual(ids(split(A, A.id, 'row', B, false)), [B.id, A.id]);
  assert.equal(split(A, 'nope', 'row', B), A, 'unknown target returns same root');
});
check('close collapses the parent and returns null for the last leaf', () => {
  const r = split(A, A.id, 'row', B);
  assert.equal(close(r, B.id)?.id, A.id);
  assert.equal(close(A, A.id), null);
  assert.equal(close(r, 'missing'), r);
});
check('close in a 3-level tree keeps the rest intact', () => {
  let r: Node = split(A, A.id, 'row', B);
  r = split(r, B.id, 'col', C);
  r = split(r, C.id, 'row', D);
  assert.equal(leaves(r).length, 4);
  const r2 = close(r, C.id)!;
  assert.deepEqual(ids(r2), [A.id, B.id, D.id]);
});
check('neighbor is spatial', () => {
  let r: Node = split(A, A.id, 'row', B);
  r = split(r, B.id, 'col', C); // A | (B over C)
  assert.equal(neighbor(r, A.id, 'right'), B.id, 'tie broken by first/top');
  assert.equal(neighbor(r, B.id, 'down'), C.id);
  assert.equal(neighbor(r, C.id, 'up'), B.id);
  assert.equal(neighbor(r, C.id, 'left'), A.id);
  assert.equal(neighbor(r, A.id, 'left'), null);
  assert.equal(neighbor(r, A.id, 'up'), null);
  assert.equal(neighbor(A, A.id, 'right'), null);
});
check('resize clamps and keyboard resize prefers the facing edge', () => {
  const r = split(A, A.id, 'row', B);
  const sid = (r as { id: string }).id;
  assert.equal((resize(r, sid, 5) as { ratio: number }).ratio, 0.95);
  assert.equal((resize(r, sid, -1) as { ratio: number }).ratio, 0.05);
  assert.ok((resizeLeaf(r, A.id, 'right') as { ratio: number }).ratio > 0.5);
  assert.ok((resizeLeaf(r, B.id, 'left') as { ratio: number }).ratio < 0.5);
  assert.equal(resizeLeaf(r, A.id, 'down'), r, 'no ancestor on that axis');
});
check('swap and move', () => {
  let r: Node = split(A, A.id, 'row', B);
  r = split(r, B.id, 'col', C);
  assert.deepEqual(ids(swap(r, A.id, C.id)), [C.id, B.id, A.id]);
  assert.equal(swap(r, A.id, A.id), r);
  const m = move(r, A.id, C.id, 'bottom');
  assert.deepEqual(ids(m), [B.id, C.id, A.id]);
  assert.equal(move(r, A.id, A.id, 'left'), r);
  const l = layout(move(r, A.id, B.id, 'left')).leaves;
  assert.ok(l.get(A.id)!.x < l.get(B.id)!.x);
});
check('layout rects cover the unit square', () => {
  let r: Node = split(A, A.id, 'row', B);
  r = split(r, B.id, 'col', C);
  const area = [...layout(r).leaves.values()].reduce((s, x) => s + x.w * x.h, 0);
  assert.ok(Math.abs(area - 1) < 1e-9);
});
check('serialize / deserialize round-trip and validation', () => {
  let r: Node = split(A, A.id, 'row', B);
  r = split(r, B.id, 'col', C);
  const back = deserialize(JSON.parse(JSON.stringify(serialize(r))), (id) => id)!;
  assert.deepEqual(back, r);
  assert.equal(deserialize({ type: 'nope' }, (id) => id), null);
  assert.equal(deserialize(null, (id) => id), null);
  const dup = deserialize({ type: 'split', id: 's', dir: 'row', ratio: 9, a: { type: 'leaf', id: 'x', profileId: 'a' }, b: { type: 'leaf', id: 'x', profileId: 'zzz' } }, (id) => (id === 'zzz' ? 'fallback' : id))!;
  assert.equal(new Set(ids(dup)).size, 2, 'duplicate ids are regenerated');
  assert.equal((dup as { ratio: number }).ratio, 0.95);
  assert.equal(findLeaf(dup, ids(dup)[1])?.profileId, 'fallback');
});
check('cloneTree assigns fresh ids', () => {
  const r = split(A, A.id, 'row', B);
  const { root, idMap } = cloneTree(r);
  assert.ok(ids(root).every((i) => !ids(r).includes(i)));
  assert.equal(idMap.size, 3);
});
check('workspace: tabs, panes, restore', () => {
  let ws = addTab({ tabs: [], activeTabId: '' }, createTab('pwsh'));
  ws = addTab(ws, createTab('cmd'));
  assert.equal(ws.tabs.length, 2);
  const t0 = ws.tabs[0];
  ws = splitPane(ws, t0.id, t0.focusedPaneId, 'row', makeLeaf('wsl'));
  assert.equal(leaves(ws.tabs[0].root).length, 2);
  assert.equal(ws.tabs[0].focusedPaneId, leaves(ws.tabs[0].root)[1].id, 'new pane is focused');
  ws = closePane(ws, t0.id, ws.tabs[0].focusedPaneId);
  assert.equal(leaves(ws.tabs[0].root).length, 1);
  const only = closePane(ws, t0.id, ws.tabs[0].focusedPaneId);
  assert.equal(only.tabs.length, 1, 'closing the last pane closes the tab');
  assert.equal(closeTab(only, only.tabs[0].id).tabs.length, 0);
  assert.equal(moveTab(ws, 0, 1).tabs[1].id, t0.id);
  const restored = parseWorkspace(JSON.parse(JSON.stringify(toFile(ws))), (id) => id)!;
  assert.equal(restored.ws.tabs.length, 2);
  assert.equal(parseWorkspace({ version: 2 }, (i) => i), null);
  assert.equal(parseWorkspace({ version: 1, tabs: [{ root: 5 }] }, (i) => i), null);
});
process.stdout.write(`\n${passed} groups passed\n`);
