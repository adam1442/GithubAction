import { invalidateKeybindings } from '../app/keybindings';
import type { Settings } from '../app/settingsSchema';
import { appStore } from '../app/store';
import { applyChrome, type FxLevel } from './applyTheme';
import { globalTheme, onThemeChange } from './themeStore';

interface BatteryLike extends EventTarget { level: number; charging: boolean }

let lowBattery = false;

/** Effects level → concrete level. Auto = minimal on reduced-motion, low battery (<20 %, unplugged) or a hidden window. */
export function resolveFx(s: Settings): FxLevel {
  if (s.effects !== 'auto') return s.effects;
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  return reduced || lowBattery || document.hidden ? 'minimal' : 'full';
}

/** Wires settings + theme + effects to the document (CSS variables and data attributes). Event-driven only. */
export function installRuntime(): void {
  const root = document.documentElement;
  const set = (k: string, v: string): void => { if (root.dataset[k] !== v) root.dataset[k] = v; };

  const apply = (): void => {
    const s = appStore.get().settings;
    const fx = resolveFx(s);
    applyChrome(globalTheme(), s, fx);
    set('fx', fx);
    set('density', s.density);
    set('round', s.roundedCorners ? 'on' : 'off');
    set('tabbar', s.tabBar);
    set('blur', s.backgroundBlur ? 'on' : 'off');
    root.style.setProperty('--term-pad', `${s.panePadding}px`);
    root.style.setProperty('--win-alpha', String(s.windowOpacity));
  };
  const autoApply = (): void => { if (appStore.get().settings.effects === 'auto') apply(); };

  apply();
  appStore.subscribe((s, p) => {
    if (s.settings !== p.settings) {
      apply();
      if (s.settings.keybindings !== p.settings.keybindings || s.settings.altDigitTabs !== p.settings.altDigitTabs) invalidateKeybindings();
    }
    if (s.workspace.tabs.length !== p.workspace.tabs.length || s.workspace !== p.workspace) root.toggleAttribute('data-single-tab', s.workspace.tabs.length <= 1);
  });
  root.toggleAttribute('data-single-tab', appStore.get().workspace.tabs.length <= 1);
  onThemeChange(apply);
  window.matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', autoApply);
  document.addEventListener('visibilitychange', autoApply);

  const nav = navigator as Navigator & { getBattery?: () => Promise<BatteryLike> };
  void nav.getBattery?.().then((b) => {
    const check = (): void => { const low = !b.charging && b.level < 0.2; if (low !== lowBattery) { lowBattery = low; autoApply(); } };
    b.addEventListener('levelchange', check);
    b.addEventListener('chargingchange', check);
    check();
  }).catch(() => undefined);
}
