import { appStore, createStore } from '../app/store';
import type { Settings } from '../app/settingsSchema';
import { defaultTheme, themes, type Theme } from './themes';

/** Transient preview (hover in pickers, editor live edit). Never persisted. */
const runtime = createStore<{ preview: Theme | null }>({ preview: null });

export const allThemes = (): Theme[] => [...themes, ...appStore.get().settings.customThemes];
export const getTheme = (id: string | undefined): Theme | undefined => (id ? allThemes().find((t) => t.id === id) : undefined);

/** The theme driving the chrome and every pane without a profile override. */
export const globalTheme = (): Theme => runtime.get().preview ?? getTheme(appStore.get().settings.themeId) ?? defaultTheme;
/** The committed theme (ignores any preview). */
export const committedTheme = (): Theme => getTheme(appStore.get().settings.themeId) ?? defaultTheme;
export const themeFor = (profile: { themeId?: string } | undefined): Theme => getTheme(profile?.themeId) ?? globalTheme();

export function previewTheme(t: Theme | null): void { runtime.set({ preview: t }); }
export const isPreviewing = (): boolean => runtime.get().preview !== null;

const THEME_KEYS: (keyof Settings)[] = ['themeId', 'customThemes', 'vibrantAnsi', 'cursorColor', 'windowOpacity'];

/** Fires when anything that changes terminal/chrome colours changes. */
export function onThemeChange(fn: () => void): () => void {
  const offA = runtime.subscribe(fn);
  const offB = appStore.subscribe((s, p) => { if (s.settings !== p.settings && THEME_KEYS.some((k) => s.settings[k] !== p.settings[k])) fn(); });
  return () => { offA(); offB(); };
}
export const onPreviewChange = (fn: () => void): (() => void) => runtime.subscribe(fn);
