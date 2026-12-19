import type { Backend } from '../backend/types';
import { appStore, type Settings } from './store';
import { defaultSettings, migrateSettings, validateSettings } from './settingsSchema';

let backendRef: Backend | null = null;
let timer = 0;
export const MIN_FONT = 9;
export const MAX_FONT = 28;

/** Writes immediately (called on a 300 ms debounce, on page hide and by tests). */
export function flushSettings(): void {
  if (timer) { window.clearTimeout(timer); timer = 0; }
  void backendRef?.storage.save('settings', JSON.stringify(appStore.get().settings));
}

/** Load persisted settings (key `settings`): tolerant of corrupt JSON, migrates old payloads, validates every field. */
export async function initSettings(backend: Backend): Promise<Settings> {
  backendRef = backend;
  let raw: unknown = {};
  try { raw = JSON.parse((await backend.storage.load('settings')) ?? '{}'); } catch { raw = {}; }
  const { value } = validateSettings(migrateSettings(raw));
  appStore.set({ settings: value });
  window.addEventListener('pagehide', flushSettings);
  document.addEventListener('visibilitychange', () => { if (document.hidden && timer) flushSettings(); });
  return value;
}

export function updateSettings(patch: Partial<Settings>): void {
  appStore.set({ settings: { ...appStore.get().settings, ...patch } });
  if (!timer) timer = window.setTimeout(flushSettings, 300);
}

/** Replaces the whole settings object (import / JSON editor / reset). */
export function replaceSettings(next: Settings): void {
  appStore.set({ settings: next });
  flushSettings();
}

export function resetSettings(): void { replaceSettings({ ...structuredClone(defaultSettings), onboarded: true }); }

/** Public settings API: `settings.get / set / subscribe`. */
export const settings = {
  get: (): Settings => appStore.get().settings,
  set: updateSettings,
  subscribe(fn: (s: Settings, prev: Settings) => void): () => void {
    return appStore.subscribe((s, p) => { if (s.settings !== p.settings) fn(s.settings, p.settings); });
  },
};
