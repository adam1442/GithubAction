import { dim } from '../ansi';
import type { CmdCtx, CommandDef } from '../shellTypes';

/** Deliberately plain (uncoloured) output, like a piped build log: the semantic highlighter does the colouring. */
async function build(ctx: CmdCtx): Promise<number> {
  const fail = ctx.args.includes('--fail');
  const step = async (line: string, ms = 90): Promise<void> => { ctx.print(line); await ctx.sleep(ms); };
  ctx.print();
  await step('> kekenik-terminal@0.3.0 build /home/kekenik/projects/terminal');
  await step('> tsc --noEmit && vite build --mode production\n', 260);
  await step('vite v7.3.7 building for production...');
  await step('transforming (214) src/app/bootstrap.ts', 220);
  await step('src/theme/themes.ts:48:17 - warning TS6133: \'deriveUi\' is declared but its value is never read.');
  await step('src/terminal/TerminalView.ts:112:9 - warning: deprecated option "windowsMode" will be removed in v7.0.0');
  if (fail) {
    await step('src/layout/TabView.ts:231:14 - error TS2345: Argument of type \'string\' is not assignable to parameter of type \'Theme\'.', 160);
    await step('src/app/settings.ts:87:5 - error TS2322: Type \'number\' is not assignable to type \'"bar" | "block"\'.', 160);
    await step('Found 2 errors in 2 files. Build failed in 2.41s');
    await step('error: process "tsc" exited with code 2 (see https://kekenik.dev/docs/build#TS2345)');
    ctx.print(dim('  rerun without --fail for a clean build'));
    ctx.print();
    return 2;
  }
  await step('✓ 214 modules transformed.', 240);
  await step('dist/index.html                  1.62 MB │ gzip: 598.41 kB');
  await step('dist/assets/index-DqF3k9aB.css   48.20 kB │ gzip:   9.31 kB');
  await step('dist/assets/index-C81x0LmZ.js   412.77 kB │ gzip: 131.05 kB');
  await step('Compiled 214 files in 1.84s, 0 errors, 2 warnings at 2026-03-14T09:41:27Z');
  await step('Build completed successfully  (cache hit 87%, HEAD 3f9a1c2d)');
  ctx.print();
  return 0;
}

/** A tiny access log: timestamps, IPs, HTTP statuses, JSON and env vars. */
async function serve(ctx: CmdCtx): Promise<void> {
  const rows = [
    '2026-03-14T09:41:27Z INFO  listening on http://127.0.0.1:8080 ($PORT=8080)',
    '2026-03-14T09:41:29Z GET /api/users?limit=20 200 12ms from 192.168.1.14',
    '2026-03-14T09:41:30Z GET /assets/app.css 304 2ms from 192.168.1.14',
    '2026-03-14T09:41:31Z POST /api/session 201 48ms from 10.0.0.7',
    '2026-03-14T09:41:33Z GET /api/orders/9981 404 6ms from 10.0.0.7',
    '2026-03-14T09:41:34Z WARN  slow query (1240ms): SELECT * FROM orders WHERE id = 9981',
    '2026-03-14T09:41:36Z GET /api/export 500 311ms from fe80::1c2a:44ff:fe10:9a21',
    '2026-03-14T09:41:36Z ERROR unhandled exception: connection refused (db.internal:5432)',
    '{"level":"info","msg":"retry scheduled","attempt":2,"delay":"2s","trace":"a91f03c"}',
  ];
  ctx.print();
  for (const r of rows) { ctx.print(r); await ctx.sleep(140); }
  ctx.print();
}

export const buildCommands: Record<string, CommandDef> = {
  build: { desc: 'Fake compiler output with warnings, errors, paths, timings (try --fail)', group: 'Showcase', usage: 'build [--fail]', run: build },
  serve: { desc: 'Fake access log: timestamps, IPs, HTTP codes, JSON', group: 'Showcase', run: serve },
};
