import type { CmdCtx } from '../shellTypes';

const GARBAGE_BYTES = 8192;
const LEVELS = ['INFO ', 'INFO ', 'INFO ', 'DEBUG', 'WARN ', 'ERROR'];
const ROUTES = ['/api/v2/items', '/api/v2/users', '/health', '/api/v2/orders', '/static/app.js', '/api/v2/search'];

/** `cat /dev/urandom`: endless binary noise (flow-controlled, Ctrl+C stops it). ESC, BEL, SO/SI and C1 bytes are replaced so the demo cannot leave the terminal in a stuck mode. */
export async function streamGarbage(ctx: CmdCtx): Promise<void> {
  const bytes = new Uint8Array(GARBAGE_BYTES);
  while (!ctx.signal.aborted) {
    crypto.getRandomValues(bytes);
    for (let i = 0; i < bytes.length; i++) {
      const b = bytes[i];
      if (b === 0x1b || b === 0x07 || b === 0x0e || b === 0x0f || (b >= 0x80 && b < 0xa0)) bytes[i] = 0x3f;
    }
    ctx.out(String.fromCharCode(...bytes));
    await ctx.drain();
    await ctx.sleep(0);
  }
}

/** `cat bigfile.log`: 150k log lines (~14 MB) produced under the same flow control as a real PTY. */
export async function streamBigLog(ctx: CmdCtx): Promise<void> {
  const total = 150_000;
  const chunk = 1200;
  const t0 = Date.UTC(2026, 2, 2, 10, 14, 0);
  for (let n = 0; n < total; n += chunk) {
    const rows: string[] = [];
    for (let i = n; i < Math.min(total, n + chunk); i++) {
      const ms = (i * 37) % 900;
      const iso = new Date(t0 + i * 41).toISOString();
      rows.push(`${iso} ${LEVELS[i % LEVELS.length]} [worker-${(i % 8) + 1}] GET ${ROUTES[i % ROUTES.length]}/${(i * 7919) % 99991} ${i % 17 === 0 ? 404 : 200} ${ms}ms`);
    }
    ctx.out(`${rows.join('\r\n')}\r\n`);
    await ctx.drain();
    await ctx.sleep(0);
  }
}
