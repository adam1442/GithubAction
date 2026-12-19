/**
 * Host flavour on <html>: data-host = desktop | web, data-os = win10 | win11 | other, data-emulated = 1 for `?host=desktop` in a browser.
 * index.html sets the same attributes with a blocking inline script before the first paint; this module repeats the logic so a
 * strict CSP that blocks inline scripts cannot change the result. In the desktop app Rust defines `window.__KEKENIK_ENV__` first.
 */
declare global {
  interface Window {
    __KEKENIK_ENV__?: { os?: string; build?: number };
  }
}

export type HostKind = 'desktop' | 'web';

function apply(): void {
  const root = document.documentElement;
  if (root.dataset.host && root.dataset.os) return;
  const query = new URLSearchParams(window.location.search);
  const tauri = !!window.__TAURI_INTERNALS__;
  const emulated = !tauri && query.get('host') === 'desktop';
  const host: HostKind = tauri || emulated ? 'desktop' : 'web';
  const reported = tauri ? window.__KEKENIK_ENV__?.os : query.get('os');
  const os = host === 'desktop' ? (reported === 'win11' ? 'win11' : 'win10') : 'other';
  root.dataset.host = host;
  root.dataset.os = os;
  root.dataset.emulated = emulated ? '1' : '0';
  root.dataset.maximized ??= 'false';
  root.dataset.fullscreen ??= 'false';
  root.dataset.focused ??= 'true';
}

apply();

export const hostKind = (): HostKind => (document.documentElement.dataset.host === 'desktop' ? 'desktop' : 'web');
