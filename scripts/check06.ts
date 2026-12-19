// Stage 06 unit checks: OutputPump chunking/ack invariants, surrogate-safe slicing. Run: npx tsx scripts/check06.ts
const g = globalThis as unknown as Record<string, unknown>;
g.document = { visibilityState: 'visible', addEventListener() {}, documentElement: { classList: { toggle() {} } } };
g.window = { setTimeout, clearTimeout };
g.requestAnimationFrame = (cb: () => void) => setTimeout(cb, 0) as unknown as number;
g.cancelAnimationFrame = (id: number) => clearTimeout(id as unknown as NodeJS.Timeout);

const { OutputPump, MAX_CHUNK } = await import('../src/terminal/outputPump');
const { sliceEnd } = await import('../src/terminal/bigText');

let fails = 0;
const ok = (name: string, cond: boolean, extra = '') => { if (!cond) fails++; console.log(`${cond ? '  ok ' : ' FAIL'} ${name}${extra ? ` — ${extra}` : ''}`); };
const tick = () => new Promise<void>((r) => setTimeout(r, 15));

// 1) mixed packet sizes: every write ≤ 64 KB, bytes + order preserved, acks == bytes written
{
  const writes: Uint8Array[] = [];
  let acked = 0;
  const pump = new OutputPump((chunk, done) => { writes.push(chunk); done(); }, (n) => { acked += n; });
  const sizes = [10, 70_000, 65_536, 3, 200_000, 1, 64_000, 1_500, 131_072];
  let total = 0;
  let c = 0;
  const expect: number[] = [];
  for (const n of sizes) { const a = new Uint8Array(n); for (let i = 0; i < n; i++) { a[i] = c++ & 255; } total += n; pump.push(a); }
  await tick();
  const merged = new Uint8Array(writes.reduce((a, w) => a + w.length, 0));
  let off = 0;
  for (const w of writes) { merged.set(w, off); off += w.length; }
  let intact = merged.length === total;
  for (let i = 0; i < merged.length && intact; i++) if (merged[i] !== (i & 255)) intact = false;
  ok('every write ≤ 64 KB', writes.every((w) => w.length <= MAX_CHUNK), `${writes.length} writes, max ${Math.max(...writes.map((w) => w.length))}`);
  ok('bytes and order preserved', intact);
  ok('ack total equals bytes written', acked === total, `${acked}/${total}`);
  ok('queue empty', pump.pending === 0);
  void expect;
}
// 2) many tiny packets are merged (no per-packet write)
{
  let writes = 0;
  const pump = new OutputPump((_c, done) => { writes++; done(); }, () => {});
  for (let i = 0; i < 5000; i++) pump.push(new Uint8Array(100));
  await tick();
  ok('5000 × 100 B packets → 8 writes', writes === Math.ceil(500_000 / MAX_CHUNK), `${writes} writes`);
}
// 3) flushNow keeps ordering ahead of an exit banner; dispose drops the queue
{
  const seen: number[] = [];
  const pump = new OutputPump((c, done) => { seen.push(c.length); done(); }, () => {});
  pump.push(new Uint8Array(10)); pump.flushNow();
  ok('flushNow is synchronous', seen.length === 1 && pump.pending === 0);
  pump.push(new Uint8Array(10)); pump.dispose(); await tick();
  ok('dispose discards pending data', seen.length === 1);
}
// 4) slicing never splits a surrogate pair
{
  const text = 'a'.repeat(9) + '😀' + 'b'.repeat(5);
  const end = sliceEnd(text, 0, 10);
  ok('sliceEnd keeps surrogate pairs whole', text.slice(0, end).endsWith('😀'), `end=${end}`);
}
console.log(fails ? `\n${fails} FAILED` : '\nall passed');
process.exit(fails ? 1 : 0);
