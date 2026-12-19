import { isAppVisible } from '../app/visibility';

/** Largest slice handed to `term.write` in one call. */
export const MAX_CHUNK = 64 * 1024;

/**
 * PTY → xterm pipeline. Incoming packets are queued and written once per animation frame as chunks of at most 64 KB
 * (small packets are merged, big ones are sliced without copying). `ack` is called from xterm's write callback, so the
 * backend's flow control (pause at 128 KB un-acked) reflects what the parser really consumed.
 * While the window is hidden rAF is paused, so a one-shot timeout keeps draining the queue (buffers stay current).
 */
export class OutputPump {
  private queue: Uint8Array[] = [];
  private queued = 0;
  private raf = 0;
  private tmo = 0;
  private dead = false;

  constructor(
    private readonly write: (chunk: Uint8Array, done: () => void) => void,
    private readonly ack: (bytes: number) => void,
  ) {}

  get pending(): number { return this.queued; }

  push(data: Uint8Array): void {
    if (this.dead || data.length === 0) return;
    this.queue.push(data);
    this.queued += data.length;
    this.arm();
  }

  /** Re-pick rAF vs timeout after a visibility change. */
  rearm(): void {
    if (this.dead || this.queued === 0) return;
    this.cancel();
    this.arm();
  }

  /** Synchronously hands everything to xterm (used before the exit banner so ordering is preserved). */
  flushNow(): void {
    this.cancel();
    this.drain();
  }

  dispose(): void {
    this.dead = true;
    this.cancel();
    this.queue = [];
    this.queued = 0;
  }

  private arm(): void {
    if (this.raf || this.tmo) return;
    if (isAppVisible()) this.raf = requestAnimationFrame(this.tick);
    else this.tmo = window.setTimeout(this.tick, 0);
  }

  private cancel(): void {
    if (this.raf) cancelAnimationFrame(this.raf);
    if (this.tmo) window.clearTimeout(this.tmo);
    this.raf = 0;
    this.tmo = 0;
  }

  private readonly tick = (): void => {
    this.raf = 0;
    this.tmo = 0;
    this.drain();
  };

  private drain(): void {
    while (this.queued > 0 && !this.dead) {
      const chunk = this.take();
      const n = chunk.length;
      this.write(chunk, () => this.ack(n));
    }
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
