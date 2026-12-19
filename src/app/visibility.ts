/**
 * Single source of truth for "can the user see the app?". Browser: `visibilitychange`.
 * Desktop host (Rust/Tauri) calls `window.onVisibilityChange(visible)` on minimize / hide / restore (docs/BACKEND_CONTRACT.md).
 * While hidden every optional pass (highlighter, overlay refresh, git refresh) is skipped; PTY data keeps flowing into the buffers.
 */
declare global {
  interface Window {
    /** Contract hook, called by the host. */
    onVisibilityChange?: (visible: boolean) => void;
  }
}

type Listener = (visible: boolean) => void;
const listeners = new Set<Listener>();
let hostHidden = false;
let last = true;

export const isAppVisible = (): boolean => !hostHidden && document.visibilityState !== 'hidden';

export function onVisibility(cb: Listener): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

function emit(): void {
  const v = isAppVisible();
  if (v === last) return;
  last = v;
  // display:none also lets xterm's IntersectionObserver pause its renderer while the host window is hidden
  document.documentElement.classList.toggle('is-host-hidden', hostHidden);
  listeners.forEach((cb) => cb(v));
}

export function installVisibility(): void {
  last = isAppVisible();
  document.addEventListener('visibilitychange', emit);
  window.onVisibilityChange = (visible: boolean) => { hostHidden = !visible; emit(); };
}
