import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { Backend } from '../backend/types';
import { settings } from './settings';

/** Native-only browser-default suppression and host events. No polling or perpetual loops. */
export function installNativeShell(backend: Backend): () => void {
  if (backend.kind !== 'tauri') return () => undefined;
  const offs: (() => void)[] = [];
  let disposed = false;
  const later = (off: () => void): void => { if (disposed) off(); else offs.push(off); };

  const keydown = (event: KeyboardEvent): void => {
    const k = event.key.toLowerCase();
    if (event.key === 'F5' || event.key === 'F12' || (event.ctrlKey && ['r', 'p', 's'].includes(k))) {
      event.preventDefault(); event.stopImmediatePropagation();
    }
  };
  const context = (event: Event): void => event.preventDefault();
  const wheel = (event: WheelEvent): void => { if (event.ctrlKey) event.preventDefault(); };
  document.addEventListener('keydown', keydown, true);
  document.addEventListener('contextmenu', context);
  document.addEventListener('wheel', wheel, { capture: true, passive: false });
  offs.push(() => {
    document.removeEventListener('keydown', keydown, true);
    document.removeEventListener('contextmenu', context);
    document.removeEventListener('wheel', wheel, { capture: true });
  });

  const applyWindowSettings = (s: ReturnType<typeof settings.get>): void => {
    void invoke('window_effect', { effect: s.backgroundBlur ? 'acrylic' : 'none' }).catch(() => undefined);
    void invoke('window_opacity', { opacity: s.windowOpacity }).catch(() => undefined);
  };
  applyWindowSettings(settings.get());
  offs.push(settings.subscribe(applyWindowSettings));
  void listen<boolean>('window-visibility', (event) => window.onVisibilityChange?.(event.payload)).then((off) => later(off)).catch(() => undefined);

  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== 'drop' || disposed) return;
    const paths = event.payload.paths.filter((p) => typeof p === 'string' && p.length > 0);
    if (paths.length) window.dispatchEvent(new CustomEvent<string[]>('kekenik:native-drop', { detail: paths }));
  }).then((off) => later(off)).catch(() => undefined);

  const host = document.querySelector('.window');
  const nativeWindow = getCurrentWindow() as unknown as { startResizeDragging?: (direction: string) => Promise<void> };
  if (host && typeof nativeWindow.startResizeDragging === 'function') {
    for (const direction of ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw']) {
      const edge = document.createElement('div');
      edge.className = `resize-edge is-${direction}`;
      edge.addEventListener('pointerdown', (event) => {
        event.preventDefault();
        void nativeWindow.startResizeDragging?.(direction).catch(() => undefined);
      });
      host.append(edge);
      offs.push(() => edge.remove());
    }
  }
  const noNavigate = (event: Event): void => event.preventDefault();
  document.addEventListener('dragover', noNavigate);
  document.addEventListener('drop', noNavigate);
  offs.push(() => { document.removeEventListener('dragover', noNavigate); document.removeEventListener('drop', noNavigate); });

  // Rust keeps the window hidden until the first painted frame signals readiness.
  requestAnimationFrame(() => {
    void invoke('app_ready').catch(() => { void getCurrentWindow().show().catch(() => undefined); });
  });
  return () => { disposed = true; for (const off of offs.splice(0).reverse()) off(); };
}
