/** Resource accounting + leak-free disposal helpers shared by every terminal pane. */
export const counters = { terminals: 0, listeners: 0, ptys: 0, observers: 0 };

export const WEBGL_CAP = 8;
const webglOwners = new Set<object>();
/** At most WEBGL_CAP simultaneous WebGL contexts; the rest render with the DOM renderer. */
export const webglPool = {
  acquire(owner: object): boolean {
    if (webglOwners.has(owner)) return true;
    if (webglOwners.size >= WEBGL_CAP) return false;
    webglOwners.add(owner);
    return true;
  },
  release(owner: object): void { webglOwners.delete(owner); },
  get size(): number { return webglOwners.size; },
};

/** Collects disposers (event listeners, xterm disposables, observers) and counts them for `__kekenikDebug.stats()`. */
export class Bag {
  private offs: (() => void)[] = [];
  private listenerCount = 0;

  on(target: EventTarget, type: string, fn: EventListenerOrEventListenerObject, opts?: AddEventListenerOptions | boolean): void {
    target.addEventListener(type, fn, opts);
    this.add(() => target.removeEventListener(type, fn, opts));
  }

  observe(ro: ResizeObserver, el: Element): void {
    ro.observe(el);
    counters.observers++;
    this.offs.push(() => { ro.disconnect(); counters.observers--; });
  }

  add(d: (() => void) | { dispose(): void }): void {
    counters.listeners++;
    this.listenerCount++;
    this.offs.push(typeof d === 'function' ? d : () => d.dispose());
  }

  dispose(): void {
    for (const off of this.offs.splice(0).reverse()) {
      try { off(); } catch { /* disposers must never throw into the teardown path */ }
    }
    counters.listeners -= this.listenerCount;
    this.listenerCount = 0;
  }
}
