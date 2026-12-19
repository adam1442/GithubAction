import { BOLD, RESET, c, dim, fg, palette } from '../ansi';
import type { CommandDef } from '../shellTypes';
import { freezeTimers, simulateHiddenRequested, thawTimers } from '../simHidden';

const SPINNER = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
const TOTAL_BYTES = 8 * 1024 * 1024;
const BLOCK_BYTES = 48 * 1024;
const VERBS = ['GET', 'GET', 'GET', 'HEAD'];
const STATES = ['200', '200', '304', '200'];

/** One macrotask hop that needs no timer (MessageChannel is never throttled), so the simulation runs at full speed even when timers are frozen. */
const channel = new MessageChannel();
const hops: (() => void)[] = [];
channel.port1.onmessage = () => { hops.shift()?.(); };
const hop = (): Promise<void> => new Promise((resolve) => { hops.push(resolve); channel.port2.postMessage(0); });

function block(n: number): string {
  let out = '';
  let i = n;
  while (out.length < BLOCK_BYTES) {
    const pkg = `@scope-${i % 97}/package-${(i * 7919) % 4093}`;
    out += `${dim('npm')} ${fg(palette.cyan)}http fetch${RESET} ${VERBS[i % 4]} ${STATES[i % 4]} https://registry.npmjs.org/${pkg.replace('/', '%2f')} ${(i * 13) % 180}ms (${i % 3 === 0 ? 'cache hit' : 'cache miss'})\r\n`;
    i++;
  }
  return out;
}

/** `npmsim`: ~8 MB of install-like output with a live spinner, under the same flow control as a real PTY. */
export const npmsim: CommandDef = {
  desc: 'Simulated npm install: 8 MB of output (try ?simulateHidden=1)',
  group: 'Showcase',
  async run(ctx) {
    const hidden = simulateHiddenRequested();
    if (hidden) freezeTimers();
    const t0 = performance.now();
    let sent = 0;
    let n = 0;
    try {
      ctx.print(`${c(palette.violet, 'npmsim', BOLD)} ${dim(hidden ? '— window simulated as hidden: rAF stopped, timers frozen' : '— install in progress')}`);
      while (sent < TOTAL_BYTES && !ctx.signal.aborted) {
        const text = block(n);
        n += 400;
        sent += text.length;
        ctx.out(`${text}\x1b[2K\r${fg(palette.pink)}${SPINNER[(n / 400) % SPINNER.length]}${RESET} reify:${(sent / TOTAL_BYTES * 100).toFixed(0)}%`);
        await ctx.drain();
        await hop();
      }
    } finally {
      const parked = hidden ? thawTimers() : null;
      ctx.print();
      if (!ctx.signal.aborted) {
        ctx.print(`${fg(palette.green)}added 1337 packages${RESET} ${dim(`· ${(sent / 1048576).toFixed(1)} MB of output · ${((performance.now() - t0) / 1000).toFixed(1)} s`)}`);
        if (parked) ctx.print(dim(`finished while "hidden": ${parked.timers} timer(s) and ${parked.frames} frame(s) were deferred, no byte was held back`));
      }
    }
    return 0;
  },
};
