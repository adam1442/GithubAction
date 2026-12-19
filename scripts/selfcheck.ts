// Run with: npx tsx scripts/selfcheck.ts
import assert from 'node:assert/strict';
import { close, cloneTree, deserialize, findLeaf, layout, leaves, makeLeaf, move, neighbor, resize, resizeLeaf, serialize, split, swap, type Node } from '../src/layout/paneTree';
import { addTab, closePane, closeTab, createTab, duplicateTab, moveTab, parseWorkspace, splitPane, toFile } from '../src/layout/workspace';
import { compactPath, lastSegment, normalizeCwd, parseOsc7, parseOsc99, resolveSpawnCwd, type ParsedCwd } from '../src/terminal/cwd';
import { decideStartupWorkspace } from '../src/app/startup';
import { migrateSettings, validateSettings, defaultSettings } from '../src/app/settingsSchema';
import { HIDDEN_ACK_CAP, OutputPump } from '../src/terminal/outputPump';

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

// ───────── Fix 02: cwd parsing / translation, startup decision, settings migration

const win = (path: string): ParsedCwd => ({ path, kind: 'win' });
const wsl = (path: string, distro?: string): ParsedCwd => ({ path, kind: 'wsl', ...(distro ? { distro } : {}) });
check('cwd: OSC 7 file URLs (Windows)', () => {
  assert.deepEqual(parseOsc7('file:///C:/Users/My%20Name/dir'), win('C:\\Users\\My Name\\dir'));
  assert.deepEqual(parseOsc7('file://HOSTNAME/C:/Users/me'), win('C:\\Users\\me'));
  assert.deepEqual(parseOsc7('file:///c:/'), win('C:\\'));
  assert.deepEqual(parseOsc7('file://PC/D:/Projects/app/'), win('D:\\Projects\\app'));
  assert.deepEqual(parseOsc7('file:///C:/Users/me/%D8%A7%D8%B3%D9%86%D8%A7%D8%AF'), win('C:\\Users\\me\\اسناد'));
});
check('cwd: OSC 7 file URLs (WSL / Linux)', () => {
  assert.deepEqual(parseOsc7('file://wsl.localhost/Ubuntu/home/x'), wsl('/home/x', 'Ubuntu'));
  assert.deepEqual(parseOsc7('file://wsl$/Debian/'), wsl('/', 'Debian'));
  assert.deepEqual(parseOsc7('file://Ubuntu/home/x/', { profileKind: 'wsl' }), wsl('/home/x', 'Ubuntu'));
  assert.deepEqual(parseOsc7('file://Ubuntu/home/x'), wsl('/home/x', 'Ubuntu'));
  assert.deepEqual(parseOsc7('file://anything/home/x', { profileKind: 'wsl', wslDistro: 'Arch' }), wsl('/home/x', 'Arch'));
  assert.deepEqual(parseOsc7('file:///home/me/%D9%BE%D8%B1%D9%88%DA%98%D9%87'), wsl('/home/me/پروژه'));
  assert.deepEqual(parseOsc7('file:///', { profileKind: 'wsl', wslDistro: 'Ubuntu' }), wsl('/', 'Ubuntu'));
});
check('cwd: Git Bash MSYS paths and UNC hosts', () => {
  assert.deepEqual(parseOsc7('file://PC/c/Users/me', { profileKind: 'gitbash' }), win('C:\\Users\\me'));
  assert.equal(parseOsc7('file://PC/usr/bin', { profileKind: 'gitbash' }), null);
  assert.deepEqual(parseOsc7('file://srv/share/dir', { profileKind: 'powershell' }), win('\\\\srv\\share\\dir'));
});
check('cwd: OSC 9;9 plain paths', () => {
  assert.deepEqual(parseOsc99('9;"C:\\path with spaces\\x"'), win('C:\\path with spaces\\x'));
  assert.deepEqual(parseOsc99('9;C:\\Users\\me\\'), win('C:\\Users\\me'));
  assert.deepEqual(parseOsc99('9;"C:\\"'), win('C:\\'));
  assert.deepEqual(parseOsc99('9;"d:"'), win('D:\\'));
  assert.deepEqual(parseOsc99('9;"\\\\server\\share\\dir\\"'), win('\\\\server\\share\\dir'));
  assert.deepEqual(parseOsc99('9;"\\\\wsl.localhost\\Ubuntu\\home\\x"'), wsl('/home/x', 'Ubuntu'));
  assert.deepEqual(parseOsc99('9;"C:/Users/me/dev"'), win('C:\\Users\\me\\dev'));
  assert.deepEqual(parseOsc99('9;"C:\\Users\\me\\پوشه"'), win('C:\\Users\\me\\پوشه'));
  assert.equal(parseOsc99('4;1;50'), null);
  assert.equal(parseOsc99('9;'), null);
});
check('cwd: tilde, garbage and relative input', () => {
  assert.deepEqual(normalizeCwd('~', { home: 'C:\\Users\\me' }), win('C:\\Users\\me'));
  assert.deepEqual(normalizeCwd('~/src', { home: 'C:\\Users\\me' }), win('C:\\Users\\me\\src'));
  assert.deepEqual(normalizeCwd('~/src', { profileKind: 'wsl' }), wsl('~/src'));
  assert.equal(normalizeCwd('relative\\dir'), null);
  assert.equal(normalizeCwd('   '), null);
  assert.equal(parseOsc7('not a url'), null);
});
check('cwd: resolveSpawnCwd translation rules', () => {
  assert.deepEqual(resolveSpawnCwd(win('D:\\Projects\\app'), { kind: 'powershell' }), { cwd: 'D:\\Projects\\app' });
  assert.deepEqual(resolveSpawnCwd(win('D:\\x'), { kind: 'gitbash' }), { cwd: 'D:\\x' });
  assert.deepEqual(resolveSpawnCwd(win('D:\\x'), { kind: 'wsl' }), { cwd: 'D:\\x' });
  assert.deepEqual(resolveSpawnCwd(wsl('/home/x', 'Ubuntu'), { kind: 'wsl', wslDistro: 'ubuntu' }), { cwd: '/home/x' });
  assert.deepEqual(resolveSpawnCwd(wsl('/home/x', 'Ubuntu'), { kind: 'powershell' }), { cwd: '\\\\wsl.localhost\\Ubuntu\\home\\x' });
  assert.ok(resolveSpawnCwd(wsl('/home/x', 'Ubuntu'), { kind: 'cmd' }).note);
  assert.ok(resolveSpawnCwd(wsl('/home/x', 'Ubuntu'), { kind: 'gitbash' }).note);
  assert.ok(resolveSpawnCwd(wsl('/home/x', 'Ubuntu'), { kind: 'wsl', wslDistro: 'Debian' }).note);
  assert.deepEqual(resolveSpawnCwd(null, { kind: 'cmd' }), {});
});
check('cwd: tab titles and status-bar breadcrumb', () => {
  assert.equal(lastSegment('C:\\Users\\me\\app'), 'app');
  assert.equal(lastSegment('C:\\Users\\me'), '~');
  assert.equal(lastSegment('C:\\'), 'C:');
  assert.equal(lastSegment('/home/x/proj/'), 'proj');
  assert.equal(compactPath('C:\\Users\\me\\proj'), '~\\proj');
  assert.equal(compactPath('D:\\a\\b\\c\\d\\e'), 'D:\\…\\d\\e');
  assert.equal(compactPath('/home/x'), '~');
});

const settingsBase = { startupMode: 'clean' as const, restoreScrollback: true, startDirectory: '' };
const savedWs = (() => { const a = createTab('pwsh', 'C:\\old'); const b = createTab('cmd'); return { ws: addTab(addTab({ tabs: [], activeTabId: '' }, a), b), scrollback: { [a.focusedPaneId]: 'old output' } }; })();
check('startup: clean ignores the saved workspace and scrollback', () => {
  const d = decideStartupWorkspace({ settings: settingsBase, saved: savedWs, openRequest: null, defaultProfileId: 'pwsh' });
  assert.equal(d.kind, 'clean');
  assert.equal(d.workspace.tabs.length, 1);
  assert.equal(leaves(d.workspace.tabs[0].root)[0].cwd, undefined);
  assert.equal(d.scrollback, null);
  assert.equal(d.discardSaved, true);
  const dir = decideStartupWorkspace({ settings: { ...settingsBase, startDirectory: 'D:\\work' }, saved: savedWs, openRequest: null, defaultProfileId: 'pwsh' });
  assert.equal(leaves(dir.workspace.tabs[0].root)[0].cwd, 'D:\\work');
});
check('startup: restore brings the previous tabs back', () => {
  const d = decideStartupWorkspace({ settings: { ...settingsBase, startupMode: 'restore' }, saved: savedWs, openRequest: null, defaultProfileId: 'pwsh' });
  assert.equal(d.kind, 'restore');
  assert.equal(d.workspace.tabs.length, 2);
  assert.deepEqual(d.scrollback, savedWs.scrollback);
  assert.equal(d.discardSaved, false);
  const none = decideStartupWorkspace({ settings: { ...settingsBase, startupMode: 'restore' }, saved: null, openRequest: null, defaultProfileId: 'pwsh' });
  assert.equal(none.workspace.tabs.length, 1);
  const noSb = decideStartupWorkspace({ settings: { ...settingsBase, startupMode: 'restore', restoreScrollback: false }, saved: savedWs, openRequest: null, defaultProfileId: 'pwsh' });
  assert.equal(noSb.scrollback, null);
});
check('startup: an open request is exactly one tab (clean) or one extra tab (restore)', () => {
  const req = { cwd: 'E:\\proj' };
  const c = decideStartupWorkspace({ settings: settingsBase, saved: savedWs, openRequest: req, defaultProfileId: 'pwsh' });
  assert.equal(c.kind, 'openRequest');
  assert.equal(c.workspace.tabs.length, 1);
  assert.equal(leaves(c.workspace.tabs[0].root)[0].cwd, 'E:\\proj');
  const r = decideStartupWorkspace({ settings: { ...settingsBase, startupMode: 'restore' }, saved: savedWs, openRequest: req, defaultProfileId: 'pwsh' });
  assert.equal(r.workspace.tabs.length, 3);
  assert.equal(leaves(r.workspace.tabs[2].root)[0].cwd, 'E:\\proj');
  assert.equal(r.workspace.activeTabId, r.workspace.tabs[2].id);
  assert.equal(decideStartupWorkspace({ settings: settingsBase, saved: null, openRequest: {}, defaultProfileId: 'pwsh' }).kind, 'clean');
});
check('settings: restoreSession migrates to startupMode without flipping the choice', () => {
  assert.equal(validateSettings(migrateSettings({ version: 2, restoreSession: false })).value.startupMode, 'clean');
  assert.equal(validateSettings(migrateSettings({ version: 2, restoreSession: true })).value.startupMode, 'restore');
  assert.equal(validateSettings(migrateSettings({ version: 2 })).value.startupMode, 'clean');
  assert.equal(defaultSettings.startupMode, 'clean');
  assert.equal(validateSettings(migrateSettings({ version: 2, restoreSession: false })).errors.length, 0);
});
check('workspace: duplicateTab opens every pane in its live directory', () => {
  const t = createTab('pwsh', 'C:\\start');
  const ws = addTab({ tabs: [], activeTabId: '' }, t);
  const copy = duplicateTab(ws, t.id, (id) => (id === t.focusedPaneId ? 'D:\\now' : undefined));
  assert.equal(leaves(copy.tabs[1].root)[0].cwd, 'D:\\now');
  assert.equal(leaves(duplicateTab(ws, t.id).tabs[1].root)[0].cwd, 'C:\\start');
});


// ───────── Fix 03: the output pump must not depend on rAF, timers, idle callbacks, focus or visibility

interface FakeTerm { write(chunk: Uint8Array, done: () => void): void; pending: (() => void)[]; bytes: number; sum: number }
const fakeTerm = (autoDone: boolean): FakeTerm => {
  const term: FakeTerm = { pending: [], bytes: 0, sum: 0, write(chunk, done) { term.bytes += chunk.length; for (let i = 0; i < chunk.length; i += 997) term.sum = (term.sum * 31 + chunk[i]) >>> 0; if (autoDone) done(); else term.pending.push(done); } };
  return term;
};
/** Backend model: reads while un-acked < 128 KB (Active mode of the Rust FlowController), 64 KB packets, deterministic bytes. */
const runBackend = (total: number, pump: OutputPump, state: { unacked: number }, flushTasks: () => void, from = 0): { sent: number; sum: number } => {
  let sent = from;
  let sum = 0;
  while (sent < total && state.unacked < 128 * 1024) {
    const n = Math.min(64 * 1024 - 1, total - sent);
    const chunk = new Uint8Array(n);
    for (let i = 0; i < n; i++) chunk[i] = (sent + i) % 251;
    for (let i = 0; i < n; i += 997) sum = (sum * 31 + chunk[i]) >>> 0;
    state.unacked += n;
    sent += n;
    pump.push(chunk);
    flushTasks();
  }
  return { sent, sum };
};

check('pump: hidden window with frozen timers still parses and acks 16 MB, then everything after the thaw', () => {
  const g = globalThis as Record<string, unknown>;
  const saved = { raf: g.requestAnimationFrame, ric: g.requestIdleCallback, st: g.setTimeout, si: g.setInterval };
  let scheduled = 0;
  const trap = (): number => { scheduled++; return 0; };
  g.requestAnimationFrame = trap; g.requestIdleCallback = trap; g.setTimeout = trap; g.setInterval = trap; // "hidden": nothing may ever be scheduled on these
  try {
    const TOTAL = 20 * 1024 * 1024;
    const tasks: (() => void)[] = [];
    const term = fakeTerm(false); // xterm's own setTimeout never fires while hidden → write callbacks are withheld
    const state = { unacked: 0 };
    const pump = new OutputPump({ write: (c, d) => term.write(c, d), ack: (n) => { state.unacked -= n; }, isHidden: () => true, schedule: (fn) => tasks.push(fn) });
    const flushTasks = (): void => { while (tasks.length) tasks.shift()!(); };
    let r = runBackend(TOTAL, pump, state, flushTasks);
    assert.ok(r.sent >= HIDDEN_ACK_CAP, `backend must not stall at the 128 KB limit (sent ${r.sent})`);
    assert.equal(pump.stats.written, pump.stats.received, 'every received byte was handed to the terminal');
    assert.ok(pump.stats.hiddenAcks >= HIDDEN_ACK_CAP - 64 * 1024, 'acked on receipt while hidden');
    // thaw: xterm's timers run again, callbacks fire, the backend continues
    let sum = r.sum; let sent = r.sent;
    while (sent < TOTAL || term.pending.length) {
      term.pending.splice(0).forEach((d) => d());
      const more = runBackend(TOTAL, pump, state, flushTasks, sent);
      sum = (more.sent > sent) ? ((sum * 31) + more.sum) >>> 0 : sum;
      sent = more.sent;
    }
    assert.equal(sent, TOTAL);
    assert.equal(pump.stats.received, TOTAL);
    assert.equal(pump.stats.written, TOTAL);
    assert.equal(pump.stats.acked, TOTAL, 'all acks sent exactly once');
    assert.equal(state.unacked, 0);
    assert.equal(scheduled, 0, 'nothing was scheduled on rAF / idle / timers');
  } finally { g.requestAnimationFrame = saved.raf; g.requestIdleCallback = saved.ric; g.setTimeout = saved.st; g.setInterval = saved.si; }
});
check('pump: visible window acks after the parser, merges packets and keeps byte order', () => {
  const tasks: (() => void)[] = [];
  const seen: number[] = [];
  const acks: number[] = [];
  const pump = new OutputPump({ write: (c, d) => { seen.push(...c); d(); }, ack: (n) => acks.push(n), isHidden: () => false, schedule: (fn) => tasks.push(fn) });
  pump.push(Uint8Array.of(1, 2)); pump.push(Uint8Array.of(3)); pump.push(Uint8Array.of(4, 5, 6));
  assert.equal(tasks.length, 1, 'one microtask flush per burst');
  assert.equal(seen.length, 0, 'nothing is written before the flush');
  tasks.shift()!();
  assert.deepEqual(seen, [1, 2, 3, 4, 5, 6]);
  assert.deepEqual(acks, [6], 'one merged write → one ack of the same size');
  const big = new Uint8Array(150_000).fill(7);
  pump.push(big); tasks.shift()!();
  assert.equal(acks.reduce((a, b) => a + b, 0), 150_006);
  assert.ok(acks.slice(1).every((n) => n <= 64 * 1024), 'slices of at most 64 KB');
  pump.dispose(); pump.push(Uint8Array.of(9)); assert.equal(tasks.length, 0);
});
check('settings: Fix 03 keys exist, validate and keep their defaults', () => {
  assert.equal(defaultSettings.keepRenderingActiveInBackground, true);
  assert.equal(defaultSettings.backgroundBufferMB, 64);
  assert.equal(defaultSettings.longCommandSeconds, 10);
  assert.equal(defaultSettings.taskbarProgress, false);
  assert.equal(defaultSettings.osc52Write, false);
  const { value } = validateSettings({ ...defaultSettings, backgroundBufferMB: 9999, longCommandSeconds: -3 });
  assert.equal(value.backgroundBufferMB, 64);
  assert.equal(value.longCommandSeconds, 10);
});

process.stdout.write(`\n${passed} groups passed\n`);
