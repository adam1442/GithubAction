/** Startup marks: app-start → fonts-ready → terminal-ready → first-prompt (see docs/PERF_REPORT.md). */
const seen = new Set<string>();

export function markOnce(name: string): void {
  if (seen.has(name)) return;
  seen.add(name);
  try { performance.mark(name); } catch { /* User Timing unavailable */ }
}

/** Milliseconds since navigation start for every mark, plus first (contentful) paint. */
export function startupTimings(): Record<string, number> {
  const out: Record<string, number> = {};
  const round = (n: number) => Math.round(n * 10) / 10;
  for (const e of performance.getEntriesByType?.('mark') ?? []) out[e.name] = round(e.startTime);
  for (const e of performance.getEntriesByType?.('paint') ?? []) out[e.name] = round(e.startTime);
  return out;
}
