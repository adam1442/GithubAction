import type { PtyHandle } from '../backend/types';
import type { OutputPump } from './outputPump';

interface Entry { pump: OutputPump; pty: PtyHandle }
const entries = new Map<string, Entry>();

export function registerFlow(leafId: string, pump: OutputPump, pty: PtyHandle): void { entries.set(leafId, { pump, pty }); }
export function unregisterFlow(leafId: string, pump: OutputPump): void { if (entries.get(leafId)?.pump === pump) entries.delete(leafId); }

export interface FlowRow {
  pane: string;
  bytesReceived: number;
  bytesWritten: number;
  bytesAcked: number;
  hiddenAcks: number;
  inFlight: number;
  /** Backend-side counters (desktop only). */
  queuedInBackend: number | null;
  mode: string | null;
  stalls: number | null;
  running: boolean | null;
}

/** Per-pane byte counters of the output path (frontend) plus the Rust flow controller's view (desktop). */
export async function flowSnapshot(): Promise<FlowRow[]> {
  return Promise.all([...entries].map(async ([pane, { pump, pty }]) => {
    const st = await pty.state?.().catch(() => null);
    return {
      pane, bytesReceived: pump.stats.received, bytesWritten: pump.stats.written, bytesAcked: pump.stats.acked, hiddenAcks: pump.stats.hiddenAcks,
      inFlight: pump.inFlight, queuedInBackend: st ? st.queued : null, mode: st ? st.mode : null, stalls: st ? st.stalls : null, running: st ? st.running : null,
    };
  }));
}

const mb = (n: number): string => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.round(n / 1024)} KB`);

export function describeFlow(rows: FlowRow[]): string {
  if (!rows.length) return 'No terminal sessions.';
  return rows.map((r, i) => `#${i + 1} in ${mb(r.bytesReceived)} · parsed ${mb(r.bytesWritten)} · acked ${mb(r.bytesAcked)}${r.hiddenAcks ? ` (${mb(r.hiddenAcks)} while hidden)` : ''}${r.queuedInBackend !== null ? ` · backend ${r.mode} queue ${mb(r.queuedInBackend)}${r.stalls ? ` · ${r.stalls} stall(s)` : ''}` : ''}`).join('\n');
}
