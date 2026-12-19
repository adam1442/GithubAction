import type { Backend } from '../backend/types';
import { appStore } from './store';

/**
 * Keeps the window-state attributes on <html> that window.css reads: data-maximized, data-fullscreen, data-focused, data-corners.
 * Everything is event-driven (store subscription, focus/blur, fullscreenchange); nothing polls.
 * Desktop only: tells the native side which shadow / corner strategy the chosen corner style needs.
 */
export function installWindowChrome(backend: Backend): void {
  const root = document.documentElement;
  const set = (key: string, value: string): void => {
    if (root.dataset[key] !== value) root.dataset[key] = value;
  };

  let nativeStyle = '';
  const sync = (): void => {
    const { maximized, settings } = appStore.get();
    set('maximized', String(maximized));
    set('corners', settings.cornerStyle === 'square' ? 'square' : 'round');
    if (backend.kind === 'tauri' && backend.window.setCornerStyle && settings.cornerStyle !== nativeStyle) {
      nativeStyle = settings.cornerStyle;
      void backend.window.setCornerStyle(settings.cornerStyle).catch(() => undefined);
    }
  };
  appStore.subscribe(sync);
  sync();

  const focus = (): void => set('focused', String(document.hasFocus()));
  window.addEventListener('focus', focus);
  window.addEventListener('blur', focus);
  focus();

  document.addEventListener('fullscreenchange', () => set('fullscreen', String(!!document.fullscreenElement)));
}
