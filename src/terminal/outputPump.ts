/** Largest slice handed to `term.write` in one call. */
export const MAX_CHUNK = 64 * 1024;
/** While nobody can see the pane, bytes are acknowledged on receipt as long as at most this much is waiting inside xterm's parser queue. */
export const HIDDEN_ACK_CAP = 16 * 1024 * 1024;

export interface PumpStats { received: number; written: number; acked: number; hiddenAcks: number }

export interface PumpHooks {
  /** `term.write(chunk, done)`: `done` fires when xterm's parser consumed the chunk. */
  write(chunk: Uint8Array, done: () => void): void;
  /** Backend flow control (`pty.ack`). */
  ack(bytes: number): void;
  /** True while the window is hidden / minimised / throttled: the parser callback may be delayed by the browser. */
  isHidden(): boolean;
  /** Test seam; defaults to `queueMicrotask`. */
  schedule?(fn: () => void): void;
}

/**
 * PTY → xterm pipeline (Fix 03). Pure data path: it never uses requestAnimationFrame, requestIdleCallback or timers and never asks
 * whether the window is focused, so output keeps being parsed and acknowledged while the window is minimised, covered or in the
 * background. Packets of one macrotask are merged (microtask flush, ≤ 64 KB per write).
 * `ack` normally follows xterm's write callback (flow control mirrors what the parser consumed). xterm schedules its own parsing with
 * `setTimeout`, which a hidden page may delay for seconds or minutes — so while hidden the bytes are acknowledged on receipt (bounded
 * by HIDDEN_ACK_CAP, far below xterm's 50 MB discard watermark) and the backend can never be blocked by a throttled renderer.
 */
export class OutputPump {
  readonly stats: PumpStats = { received: 0, written: 0, acked: 0, hiddenAcks: 0 };
  private queue: Uint8Array[] = [];
  private queued = 0;
  private inflight = 0;
  private scheduled = false;
  private dead = false;

  constructor(private readonly hooks: PumpHooks) {}

  get pending(): number { return this.queued; }
  /** Bytes inside xterm that its parser has not reported yet. */
  get inFlight(): number { return this.inflight; }

  push(data: Uint8Array): void {
    if (this.dead || data.length === 0) return;
    this.stats.received += data.length;
    this.queue.push(data);
    this.queued += data.length;
    if (this.scheduled) return;
    this.scheduled = true;
    (this.hooks.schedule ?? queueMicrotask)(this.flush);
  }

  /** Synchronously hands everything to xterm (used before the exit banner so ordering is preserved). */
  flushNow(): void { this.drain(); }

  dispose(): void {
    this.dead = true;
    this.queue = [];
    this.queued = 0;
  }

  private readonly flush = (): void => {
    this.scheduled = false;
    this.drain();
  };

  private drain(): void {
    while (this.queued > 0 && !this.dead) this.dispatch(this.take());
  }

  private dispatch(chunk: Uint8Array): void {
    const n = chunk.length;
    const early = this.hooks.isHidden() && this.inflight + n <= HIDDEN_ACK_CAP;
    if (early) {
      this.stats.hiddenAcks += n;
      this.sendAck(n);
    }
    this.inflight += n;
    this.stats.written += n;
    this.hooks.write(chunk, () => {
      this.inflight -= n;
      if (!early) this.sendAck(n);
    });
  }

  private sendAck(n: number): void {
    this.stats.acked += n;
    this.hooks.ack(n);
  }

  private take(): Uint8Array {
    const q = this.queue;
    const head = q[0];
    if (head.length >= MAX_CHUNK) {
      if (head.length === MAX_CHUNK) { q.shift(); this.queued -= MAX_CHUNK; return head; }
      q[0] = head.subarray(MAX_CHUNK);
      this.queued -= MAX_CHUNK;
      return head.subarray(0, MAX_CHUNK);
    }
    let n = 0;
    let i = 0;
    while (i < q.length && n + q[i].length <= MAX_CHUNK) n += q[i++].length;
    if (i === 1) { q.shift(); this.queued -= n; return head; }
    const out = new Uint8Array(n);
    let off = 0;
    for (let k = 0; k < i; k++) { out.set(q[k], off); off += q[k].length; }
    q.splice(0, i);
    this.queued -= n;
    return out;
  }
}
