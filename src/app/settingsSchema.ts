import { deriveUi, type Theme } from '../theme/themes';
import { isColor } from '../theme/color';

/** Current on-disk settings version. Bump + add a migration step below when the shape changes. */
export const SETTINGS_VERSION = 3;
export type NewTabDirectory = 'inherit' | 'profile' | 'home';

export const HL_CATEGORIES = ['errors', 'warnings', 'success', 'urls', 'paths', 'numbers', 'hashes', 'timestamps', 'ips', 'strings', 'flags', 'jsonKeys', 'envVars', 'http', 'diff', 'persian'] as const;
export type HlCategory = (typeof HL_CATEGORIES)[number];
export type HlIntensity = 'subtle' | 'normal' | 'vivid';

export interface HighlightSettings {
  enabled: boolean;
  intensity: HlIntensity;
  categories: Record<HlCategory, boolean>;
  /** Custom #rrggbb per category (absent = derived from the theme). */
  colors: Partial<Record<HlCategory, string>>;
}

export type EffectsLevel = 'full' | 'balanced' | 'minimal' | 'auto';

export interface Settings {
  version: number;
  onboarded: boolean;
  // General
  profileId?: string;
  /** What the app opens at startup. `clean` = one fresh tab (default); `restore` = the previous tabs and panes. */
  startupMode: 'clean' | 'restore';
  restoreScrollback: boolean;
  confirmClose: boolean;
  startDirectory: string;
  /** Where New tab / the + menu start: the focused pane's directory, the profile's own, or home. */
  newTabDirectory: NewTabDirectory;
  tabTitleFromCwd: boolean;
  showCwdInStatusBar: boolean;
  language: 'en';
  // Appearance
  themeId: string;
  customThemes: Theme[];
  density: 'comfortable' | 'compact';
  fontFamily: string;
  fontSize: number;
  fontWeight: number;
  fontWeightBold: number;
  lineHeight: number;
  letterSpacing: number;
  ligatures: boolean;
  cursorStyle: 'bar' | 'block' | 'underline';
  cursorBlink: boolean;
  /** Stop blinking after N seconds without typing (0 = never). */
  cursorBlinkStopSec: number;
  cursorColor: string;
  windowOpacity: number;
  backgroundBlur: boolean;
  panePadding: number;
  showPaneTitles: boolean;
  unfocusedOpacity: number;
  tabBar: 'top' | 'auto';
  roundedCorners: boolean;
  /** Window corners of the desktop app: auto = native on Windows 11, drawn by the page on Windows 10. */
  cornerStyle: 'auto' | 'rounded' | 'square';
  effects: EffectsLevel;
  vibrantAnsi: boolean;
  // Terminal
  scrollback: number;
  /** xterm accessibility tree for screen readers (off by default: DOM overhead). */
  screenReaderMode: boolean;
  /** PowerShell Compatibility Guard (WinGet "command not found" module crash). `auto` behaves like `on`. */
  guardWinGetCommandNotFound: 'auto' | 'on' | 'off';
  /** Write KekenikData/logs/spawn.log (profile, executable, arguments, environment variable names, exit codes). */
  diagnosticsLog: boolean;
  /** Fix 03: WebView2 anti-throttling flags (applied at the next start; read by Rust). */
  keepRenderingActiveInBackground: boolean;
  /** Fix 03: per-terminal buffer (MB) that keeps reading the console while the window is hidden (read by Rust). */
  backgroundBufferMB: number;
  /** Fix 03: commands longer than this notify (taskbar flash + badge, tab badge, in-app notice); 0 = every command. */
  longCommandSeconds: number;
  notifyLongCommands: boolean;
  /** Fix 03: indeterminate taskbar progress while a command runs in an unfocused window. */
  taskbarProgress: boolean;
  /** Fix 03: OSC 52 — let programs write the clipboard (size-capped). Reading it is never allowed. */
  osc52Write: boolean;
  scrollSensitivity: number;
  fastScrollSensitivity: number;
  fastScrollModifier: 'alt' | 'ctrl' | 'shift' | 'none';
  bell: 'none' | 'visual' | 'sound';
  copyOnSelect: boolean;
  rightClick: 'copy-paste' | 'menu' | 'paste';
  pasteWarnMultiline: boolean;
  pasteTrim: boolean;
  bracketedPaste: boolean;
  wordSeparators: string;
  altAsMeta: boolean;
  minimumContrast: number;
  drawBoldBright: boolean;
  mouseReporting: boolean;
  renderer: 'auto' | 'webgl' | 'dom';
  // Clipboard, mouse, links, find
  smartCtrlC: boolean;
  smartCtrlV: boolean;
  copyTrimTrailing: boolean;
  middleClickPaste: boolean;
  linkActivation: 'ctrl-click' | 'click';
  ctrlFFind: boolean;
  // Persian / RTL
  rtlShaping: boolean;
  rtlShapeInput: boolean;
  rtlParagraph: 'auto' | 'rtl' | 'ltr';
  rtlDigits: 'keep' | 'persian' | 'latin';
  persianFont: 'vazirmatn' | 'vazir-code' | 'system';
  rtlAltScreen: boolean;
  rtlLegacyDom: boolean;
  // Git
  gitEnabled: boolean;
  gitShowInTabs: boolean;
  gitShowInStatusBar: boolean;
  gitShowAheadBehind: boolean;
  gitRefreshOnFocus: boolean;
  gitMaxFiles: number;
  gitDiffMode: 'unified' | 'split';
  gitIgnoreSubmodules: boolean;
  /** Stored only: the Rust backend (Stage 07) uses it to find git.exe. Empty = PATH lookup. */
  gitPath: string;
  /** Stage 07: inject the Kekenik shell-integration scripts into shells started by the desktop app (Rust reads it from settings.json). */
  shellIntegration: boolean;
  /** Stage 07: re-point the Explorer context-menu entries when the portable folder was moved (Rust reads it at startup). */
  explorerAutoRepair: boolean;
  // Colorful output
  highlight: HighlightSettings;
  // Keys
  altDigitTabs: boolean;
  /** Command id → shortcuts that replace the defaults. */
  keybindings: Record<string, string[]>;
}

export const defaultSettings: Settings = {
  version: SETTINGS_VERSION,
  onboarded: false,
  startupMode: 'clean',
  restoreScrollback: false,
  confirmClose: true,
  startDirectory: '',
  newTabDirectory: 'inherit',
  tabTitleFromCwd: true,
  showCwdInStatusBar: true,
  language: 'en',
  themeId: 'kekenik-midnight',
  customThemes: [],
  density: 'comfortable',
  fontFamily: 'JetBrains Mono',
  fontSize: 14,
  fontWeight: 400,
  fontWeightBold: 700,
  lineHeight: 1.25,
  letterSpacing: 0,
  ligatures: false,
  cursorStyle: 'bar',
  cursorBlink: true,
  cursorBlinkStopSec: 10,
  cursorColor: '',
  windowOpacity: 1,
  backgroundBlur: false,
  panePadding: 12,
  showPaneTitles: false,
  unfocusedOpacity: 0.82,
  tabBar: 'top',
  roundedCorners: true,
  cornerStyle: 'auto',
  effects: 'auto',
  vibrantAnsi: false,
  scrollback: 5000,
  screenReaderMode: false,
  guardWinGetCommandNotFound: 'auto',
  diagnosticsLog: true,
  keepRenderingActiveInBackground: true,
  backgroundBufferMB: 64,
  longCommandSeconds: 10,
  notifyLongCommands: true,
  taskbarProgress: false,
  osc52Write: false,
  scrollSensitivity: 1,
  fastScrollSensitivity: 5,
  fastScrollModifier: 'alt',
  bell: 'visual',
  copyOnSelect: false,
  rightClick: 'copy-paste',
  pasteWarnMultiline: true,
  pasteTrim: false,
  bracketedPaste: true,
  wordSeparators: ' ()[]{}\'"`,;|<>،؛؟«»',
  altAsMeta: false,
  minimumContrast: 1,
  drawBoldBright: false,
  mouseReporting: true,
  renderer: 'auto',
  smartCtrlC: true,
  smartCtrlV: true,
  copyTrimTrailing: true,
  middleClickPaste: false,
  linkActivation: 'ctrl-click',
  ctrlFFind: true,
  rtlShaping: true,
  rtlShapeInput: true,
  rtlParagraph: 'auto',
  rtlDigits: 'keep',
  persianFont: 'vazirmatn',
  rtlAltScreen: false,
  rtlLegacyDom: false,
  gitEnabled: true,
  gitShowInTabs: true,
  gitShowInStatusBar: true,
  gitShowAheadBehind: true,
  gitRefreshOnFocus: true,
  gitMaxFiles: 2000,
  gitDiffMode: 'unified',
  gitIgnoreSubmodules: false,
  gitPath: '',
  shellIntegration: true,
  explorerAutoRepair: true,
  highlight: {
    enabled: true,
    intensity: 'normal',
    categories: Object.fromEntries(HL_CATEGORIES.map((c) => [c, c !== 'persian'])) as Record<HlCategory, boolean>,
    colors: {},
  },
  altDigitTabs: false,
  keybindings: {},
};

type Field =
  | { t: 'bool' }
  | { t: 'num'; min: number; max: number; int?: boolean }
  | { t: 'enum'; v: readonly string[] }
  | { t: 'str'; max: number }
  | { t: 'color' };

type ScalarKey = Exclude<keyof Settings, 'highlight' | 'keybindings' | 'customThemes' | 'version' | 'profileId'>;

export const FIELDS: Record<ScalarKey, Field> = {
  onboarded: { t: 'bool' }, startupMode: { t: 'enum', v: ['clean', 'restore'] }, newTabDirectory: { t: 'enum', v: ['inherit', 'profile', 'home'] }, tabTitleFromCwd: { t: 'bool' }, showCwdInStatusBar: { t: 'bool' }, restoreScrollback: { t: 'bool' }, confirmClose: { t: 'bool' },
  startDirectory: { t: 'str', max: 500 }, language: { t: 'enum', v: ['en'] },
  themeId: { t: 'str', max: 80 }, density: { t: 'enum', v: ['comfortable', 'compact'] },
  fontFamily: { t: 'str', max: 200 }, fontSize: { t: 'num', min: 9, max: 28, int: true },
  fontWeight: { t: 'num', min: 100, max: 900, int: true }, fontWeightBold: { t: 'num', min: 100, max: 900, int: true },
  lineHeight: { t: 'num', min: 1, max: 2 }, letterSpacing: { t: 'num', min: -2, max: 8, int: true },
  ligatures: { t: 'bool' }, cursorStyle: { t: 'enum', v: ['bar', 'block', 'underline'] }, cursorBlink: { t: 'bool' },
  cursorBlinkStopSec: { t: 'num', min: 0, max: 600, int: true }, cursorColor: { t: 'color' },
  windowOpacity: { t: 'num', min: 0.5, max: 1 }, backgroundBlur: { t: 'bool' }, panePadding: { t: 'num', min: 0, max: 40, int: true },
  showPaneTitles: { t: 'bool' }, unfocusedOpacity: { t: 'num', min: 0.5, max: 1 }, tabBar: { t: 'enum', v: ['top', 'auto'] },
  roundedCorners: { t: 'bool' }, cornerStyle: { t: 'enum', v: ['auto', 'rounded', 'square'] }, effects: { t: 'enum', v: ['full', 'balanced', 'minimal', 'auto'] }, vibrantAnsi: { t: 'bool' },
  scrollback: { t: 'num', min: 100, max: 100000, int: true }, screenReaderMode: { t: 'bool' }, guardWinGetCommandNotFound: { t: 'enum', v: ['auto', 'on', 'off'] }, diagnosticsLog: { t: 'bool' }, keepRenderingActiveInBackground: { t: 'bool' }, backgroundBufferMB: { t: 'num', min: 8, max: 512, int: true }, longCommandSeconds: { t: 'num', min: 0, max: 3600, int: true }, notifyLongCommands: { t: 'bool' }, taskbarProgress: { t: 'bool' }, osc52Write: { t: 'bool' }, scrollSensitivity: { t: 'num', min: 0.1, max: 10 },
  fastScrollSensitivity: { t: 'num', min: 1, max: 20 }, fastScrollModifier: { t: 'enum', v: ['alt', 'ctrl', 'shift', 'none'] },
  bell: { t: 'enum', v: ['none', 'visual', 'sound'] }, copyOnSelect: { t: 'bool' },
  rightClick: { t: 'enum', v: ['copy-paste', 'menu', 'paste'] }, pasteWarnMultiline: { t: 'bool' }, pasteTrim: { t: 'bool' },
  bracketedPaste: { t: 'bool' }, wordSeparators: { t: 'str', max: 120 }, altAsMeta: { t: 'bool' },
  minimumContrast: { t: 'num', min: 1, max: 21 }, drawBoldBright: { t: 'bool' }, mouseReporting: { t: 'bool' },
  renderer: { t: 'enum', v: ['auto', 'webgl', 'dom'] }, altDigitTabs: { t: 'bool' },
  smartCtrlC: { t: 'bool' }, smartCtrlV: { t: 'bool' }, copyTrimTrailing: { t: 'bool' }, middleClickPaste: { t: 'bool' },
  linkActivation: { t: 'enum', v: ['ctrl-click', 'click'] }, ctrlFFind: { t: 'bool' },
  rtlShaping: { t: 'bool' }, rtlShapeInput: { t: 'bool' }, rtlParagraph: { t: 'enum', v: ['auto', 'rtl', 'ltr'] },
  rtlDigits: { t: 'enum', v: ['keep', 'persian', 'latin'] }, persianFont: { t: 'enum', v: ['vazirmatn', 'vazir-code', 'system'] },
  rtlAltScreen: { t: 'bool' }, rtlLegacyDom: { t: 'bool' },
  gitEnabled: { t: 'bool' }, gitShowInTabs: { t: 'bool' }, gitShowInStatusBar: { t: 'bool' }, gitShowAheadBehind: { t: 'bool' },
  gitRefreshOnFocus: { t: 'bool' }, gitMaxFiles: { t: 'num', min: 100, max: 20000, int: true }, gitDiffMode: { t: 'enum', v: ['unified', 'split'] },
  gitIgnoreSubmodules: { t: 'bool' }, gitPath: { t: 'str', max: 500 },
  shellIntegration: { t: 'bool' }, explorerAutoRepair: { t: 'bool' },
};

export interface SettingsIssue { path: string; message: string }

function checkField(f: Field, v: unknown): { ok: true; value: unknown } | { ok: false; message: string } {
  switch (f.t) {
    case 'bool': return typeof v === 'boolean' ? { ok: true, value: v } : { ok: false, message: 'Expected true or false' };
    case 'num':
      if (typeof v !== 'number' || !Number.isFinite(v)) return { ok: false, message: 'Expected a number' };
      if (v < f.min || v > f.max) return { ok: false, message: `Must be between ${f.min} and ${f.max}` };
      return { ok: true, value: f.int ? Math.round(v) : v };
    case 'enum': return typeof v === 'string' && f.v.includes(v) ? { ok: true, value: v } : { ok: false, message: `Expected one of: ${f.v.join(', ')}` };
    case 'str': return typeof v === 'string' && v.length <= f.max ? { ok: true, value: v } : { ok: false, message: `Expected text (max ${f.max} characters)` };
    case 'color': return typeof v === 'string' && (v === '' || isColor(v)) ? { ok: true, value: v } : { ok: false, message: 'Expected a colour like #7c5cff (or empty for the theme colour)' };
  }
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);

/** Re-derives chrome tokens so stored custom themes can never drift from the current derivation rules. */
export function hydrateTheme(raw: unknown): Theme | null {
  if (!isObj(raw) || typeof raw.id !== 'string' || typeof raw.name !== 'string' || !isObj(raw.terminal) || !isObj(raw.accent)) return null;
  const t = raw.terminal;
  const a = raw.accent;
  const ansi = t.ansi;
  const cols = [t.background, t.foreground, t.cursor, t.cursorAccent, t.selectionBackground, a.from, a.to];
  if (!Array.isArray(ansi) || ansi.length !== 16 || ![...ansi, ...cols].every((c) => typeof c === 'string' && isColor(c))) return null;
  const type = raw.type === 'light' ? 'light' : 'dark';
  const terminal = {
    background: t.background as string, foreground: t.foreground as string, cursor: t.cursor as string, cursorAccent: t.cursorAccent as string,
    selectionBackground: t.selectionBackground as string, ansi: ansi as string[],
  };
  const accent = { from: a.from as string, to: a.to as string, via: typeof a.via === 'string' && isColor(a.via) ? a.via : undefined };
  return { id: raw.id, name: raw.name.slice(0, 60), type, terminal, accent, ui: deriveUi(type, terminal, accent), custom: true };
}

/** Versioned migrations: each step upgrades `version` N → N+1 on a plain object. */
const MIGRATIONS: Record<number, (r: Record<string, unknown>) => Record<string, unknown>> = {
  // v1 (Stage 02: fontSize, restore*, showPaneTitles, unfocusedOpacity, altDigitTabs, profileId) → v2 (Stage 03: full schema). All v1 keys keep their names.
  1: (r) => ({ ...r, version: 2 }),
  // v2 → v3 (Fix 02): the boolean `restoreSession` became the select `startupMode`; the user's choice is carried over, never flipped.
  2: (r) => {
    const { restoreSession, ...rest } = r;
    return { ...rest, version: 3, ...(typeof restoreSession === 'boolean' ? { startupMode: restoreSession ? 'restore' : 'clean' } : {}) };
  },
};

export function migrateSettings(raw: unknown): Record<string, unknown> {
  let r: Record<string, unknown> = isObj(raw) ? { ...raw } : {};
  let v = typeof r.version === 'number' ? r.version : 1;
  while (v < SETTINGS_VERSION) { r = MIGRATIONS[v]?.(r) ?? { ...r, version: v + 1 }; v++; }
  return r;
}

/** Validates an arbitrary object: invalid/unknown entries are reported and replaced by defaults. */
export function validateSettings(raw: unknown): { value: Settings; errors: SettingsIssue[] } {
  const errors: SettingsIssue[] = [];
  if (!isObj(raw)) return { value: structuredClone(defaultSettings), errors: [{ path: '', message: 'Settings must be a JSON object' }] };
  const out: Record<string, unknown> = structuredClone(defaultSettings) as unknown as Record<string, unknown>;
  const known = new Set<string>([...Object.keys(FIELDS), 'highlight', 'keybindings', 'customThemes', 'version', 'profileId']);
  for (const [k, v] of Object.entries(raw)) {
    if (!known.has(k)) { errors.push({ path: k, message: 'Unknown setting' }); continue; }
    if (k === 'version' || k === 'customThemes') continue;
    if (k === 'profileId') { if (typeof v === 'string') out.profileId = v; else if (v !== undefined) errors.push({ path: k, message: 'Expected a profile id' }); continue; }
    if (k === 'keybindings') {
      if (!isObj(v)) { errors.push({ path: k, message: 'Expected an object of command id → shortcut list' }); continue; }
      const kb: Record<string, string[]> = {};
      for (const [id, list] of Object.entries(v)) {
        if (Array.isArray(list) && list.every((s) => typeof s === 'string')) kb[id] = list as string[];
        else errors.push({ path: `keybindings.${id}`, message: 'Expected a list of shortcuts, e.g. ["Ctrl+Shift+P"]' });
      }
      out.keybindings = kb;
      continue;
    }
    if (k === 'highlight') {
      if (!isObj(v)) { errors.push({ path: k, message: 'Expected an object' }); continue; }
      const hl = out.highlight as HighlightSettings;
      for (const [hk, hv] of Object.entries(v)) {
        if (hk === 'enabled') { if (typeof hv === 'boolean') hl.enabled = hv; else errors.push({ path: 'highlight.enabled', message: 'Expected true or false' }); }
        else if (hk === 'intensity') { if (hv === 'subtle' || hv === 'normal' || hv === 'vivid') hl.intensity = hv; else errors.push({ path: 'highlight.intensity', message: 'Expected subtle, normal or vivid' }); }
        else if ((hk === 'categories' || hk === 'colors') && isObj(hv)) {
          for (const [ck, cv] of Object.entries(hv)) {
            if (!(HL_CATEGORIES as readonly string[]).includes(ck)) { errors.push({ path: `highlight.${hk}.${ck}`, message: 'Unknown category' }); continue; }
            if (hk === 'categories') { if (typeof cv === 'boolean') hl.categories[ck as HlCategory] = cv; else errors.push({ path: `highlight.categories.${ck}`, message: 'Expected true or false' }); }
            else if (typeof cv === 'string' && isColor(cv)) hl.colors[ck as HlCategory] = cv;
            else if (cv !== '') errors.push({ path: `highlight.colors.${ck}`, message: 'Expected a colour like #ff6b81' });
          }
        } else errors.push({ path: `highlight.${hk}`, message: 'Unknown or malformed highlight option' });
      }
      continue;
    }
    const res = checkField(FIELDS[k as ScalarKey], v);
    if (res.ok) out[k] = res.value; else errors.push({ path: k, message: res.message });
  }
  const themes = (isObj(raw) && Array.isArray(raw.customThemes) ? raw.customThemes : []).map(hydrateTheme).filter((t): t is Theme => t !== null);
  out.customThemes = themes;
  out.version = SETTINGS_VERSION;
  return { value: out as unknown as Settings, errors };
}
