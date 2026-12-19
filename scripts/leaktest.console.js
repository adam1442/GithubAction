// Leak test helper. Open the app with `?debug=1`, paste this into the DevTools console (or click "Leak (full)" in the dbg HUD).
// Opens/closes 100 tabs (each with a split), settings / palette / git panel 100×, runs `flood` 5×, then diffs __kekenikDebug.stats().
// For a stable heap number start Chromium with --js-flags=--expose-gc (the helper calls gc() when available).
(async () => {
  const dbg = window.__kekenikDebug;
  if (!dbg?.leakTest) { console.warn('Reload with ?debug=1 first'); return; }
  const r = await dbg.leakTest({ tabs: 100, panels: 100, floods: 5, onProgress: (m) => console.info(m) });
  console.table(r.delta);
  console.info(r.ok ? 'NO GROWTH' : `GROWTH: ${r.problems.join('; ')}`, r.phases);
  return r;
})();
