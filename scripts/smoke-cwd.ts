// Mock-shell parity check: `cd` → the OSC the real scripts emit → parsed → a split/new tab starts in the same directory.
// Run with: npx tsx scripts/smoke-cwd.ts
import assert from 'node:assert/strict';
import { PROFILES } from '../src/backend/mock/mockBackend';
import { MockPty } from '../src/backend/mock/mockPty';
import { cwdProfileKind, parseOsc7, parseOsc99, resolveSpawnCwd, wslDistroOf, type ParsedCwd } from '../src/terminal/cwd';
import { fromWinPath } from '../src/backend/mock/winPath';

const dec = new TextDecoder();
const tick = (ms = 30): Promise<void> => new Promise((r) => setTimeout(r, ms));

async function lastCwd(pty: MockPty, kind: ReturnType<typeof cwdProfileKind>, distro?: string): Promise<ParsedCwd | null> {
  let out = '';
  pty.onData((d) => { out += dec.decode(d); });
  const until = async (n: number): Promise<void> => {
    for (let i = 0; i < 200 && out.split('\x1b]133;B').length - 1 < n; i++) await tick(25);
  };
  await until(1); // the banner is typed out first, then the first prompt appears
  pty.write('cd ~/projects\r');
  await until(2);
  let last: ParsedCwd | null = null;
  for (const m of out.matchAll(/\x1b\](7|9);([^\x07\x1b]*)(?:\x07|\x1b\\)/g)) {
    const c = m[1] === '7' ? parseOsc7(m[2], { profileKind: kind, wslDistro: distro }) : parseOsc99(m[2], { profileKind: kind, wslDistro: distro });
    if (c) last = c;
  }
  return last;
}

for (const p of PROFILES) {
  const kind = cwdProfileKind(p);
  const pty = new MockPty(p, 100, 30, undefined);
  const cwd = await lastCwd(pty, kind, wslDistroOf(p.args));
  assert.ok(cwd, `${p.id}: reported a directory`);
  const target = resolveSpawnCwd(cwd, { kind, wslDistro: wslDistroOf(p.args) });
  assert.ok(target.cwd, `${p.id}: split inherits (${JSON.stringify(cwd)})`);
  const child = new MockPty(p, 100, 30, target.cwd);
  assert.equal(await child.getCwd(), kind === 'wsl' ? target.cwd : fromWinPath(target.cwd!), `${p.id}: the new pane starts in ~/projects`);
  assert.equal(await child.getCwd(), '/home/kekenik/projects');
  process.stdout.write(`  ok  ${p.id}: ${JSON.stringify(cwd)}\n`);
  await pty.kill(); await child.kill();
}
