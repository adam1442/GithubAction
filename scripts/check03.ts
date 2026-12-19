// Pure-logic checks for Stage 03 (run: npx tsx scripts/check03.ts)
import { defaultSettings, migrateSettings, validateSettings } from '../src/app/settingsSchema';
import { exportWindowsTerminalScheme, parseWindowsTerminalScheme } from '../src/theme/wtScheme';
import { themes } from '../src/theme/themes';
import { boostSaturation, contrast, hexToHsv } from '../src/theme/color';
import { eventToShortcut } from '../src/ui/settings/KeybindingsPanel';

let fail = 0;
const ok = (name: string, cond: boolean): void => { console.log(`${cond ? '  ok ' : ' FAIL'} ${name}`); if (!cond) fail++; };

ok('16 themes with unique ids', themes.length === 16 && new Set(themes.map((t) => t.id)).size === 16);
ok('every theme has 16 ANSI colours', themes.every((t) => t.terminal.ansi.length === 16));
ok('foreground contrast ≥ 7 everywhere', themes.every((t) => contrast(t.terminal.foreground, t.terminal.background) >= 7));
ok('2 light themes (Dawn, Latte)', themes.filter((t) => t.type === 'light').map((t) => t.id).join() === 'kekenik-dawn,catppuccin-latte');

const v1 = migrateSettings({ fontSize: 16, restoreSession: false });
const r1 = validateSettings(v1);
ok('v1 payload migrates to v2 and keeps values', r1.value.fontSize === 16 && r1.value.restoreSession === false && r1.value.version === 2 && r1.errors.length === 0);
const bad = validateSettings({ fontSize: 99, cursorStyle: 'wiggle', nope: 1, highlight: { intensity: 'loud', categories: { errors: 'yes' } } });
ok('invalid values rejected with issues and defaults kept', bad.errors.length === 5 && bad.value.fontSize === defaultSettings.fontSize);
ok('highlight defaults: persian off, rest on', !defaultSettings.highlight.categories.persian && defaultSettings.highlight.categories.errors);

const wt = parseWindowsTerminalScheme(JSON.stringify({ name: 'Campbell', background: '#0C0C0C', foreground: '#CCCCCC', cursorColor: '#FFFFFF', selectionBackground: '#FFFFFF', black: '#0C0C0C', red: '#C50F1F', green: '#13A10E', yellow: '#C19C00', blue: '#0037DA', purple: '#881798', cyan: '#3A96DD', white: '#CCCCCC', brightBlack: '#767676', brightRed: '#E74856', brightGreen: '#16C60C', brightYellow: '#F9F1A5', brightBlue: '#3B78FF', brightPurple: '#B4009E', brightCyan: '#61D6D6', brightWhite: '#F2F2F2' }));
ok('Windows Terminal import', 'theme' in wt && wt.theme.name === 'Campbell' && wt.theme.terminal.ansi[5] === '#881798' && wt.theme.type === 'dark');
if ('theme' in wt) { const back = JSON.parse(exportWindowsTerminalScheme(wt.theme)); ok('Windows Terminal export round-trip', back.purple === '#881798' && back.cursorColor === '#FFFFFF' && back.brightWhite === '#F2F2F2'); }
ok('import rejects garbage', 'error' in parseWindowsTerminalScheme('{"name":"x"}') && 'error' in parseWindowsTerminalScheme('nope'));
const custom = validateSettings({ customThemes: [{ ...(('theme' in wt) ? wt.theme : {}) }] });
ok('custom theme survives validation (UI tokens re-derived)', custom.value.customThemes.length === 1 && custom.value.customThemes[0].ui.bg1 === '#0C0C0C'.toLowerCase() || custom.value.customThemes[0]?.ui.bg1 === '#0C0C0C');
const base = '#4ec9b0';
ok('vibrant boost raises saturation ~10 %', hexToHsv(boostSaturation(base, 0.1))[1] > hexToHsv(base)[1] * 1.05 && boostSaturation('#808080', 0.1) === '#808080');
const ev = (o: Partial<KeyboardEvent>): KeyboardEvent => ({ key: '', code: '', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...o }) as KeyboardEvent;
ok('shortcut recorder format', eventToShortcut(ev({ key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true })) === 'Ctrl+Shift+P' && eventToShortcut(ev({ key: '_', code: 'Minus', altKey: true, shiftKey: true })) === 'Alt+Shift+Minus' && eventToShortcut(ev({ key: 'ArrowLeft', code: 'ArrowLeft', altKey: true })) === 'Alt+ArrowLeft');
process.exit(fail ? 1 : 0);
