import type { VNode } from 'preact';
import { setDefaultProfile, visibleProfiles } from '../../app/profiles';
import { HL_CATEGORIES, type HlCategory, type Settings } from '../../app/settingsSchema';
import { allThemes } from '../../theme/themeStore';
import { resolveFx } from '../../theme/runtime';
import { highlightPalette } from '../../terminal/highlightRules';
import { globalTheme } from '../../theme/themeStore';
import { ColorField } from './ColorPicker';
import { Segmented, Select, Slider, Stepper, Switch, TextInput } from './controls';
import { runCommand } from '../../app/commands';
import { flushSettings } from '../../app/settings';
import { ExplorerIntegrationControl } from './ExplorerRow';

export type SectionId = 'general' | 'appearance' | 'themes' | 'terminal' | 'persian' | 'colorful' | 'git' | 'profiles' | 'keybindings' | 'advanced' | 'about';

export const SECTIONS: { id: SectionId; label: string; icon: string; blurb: string; keywords: string; special?: boolean }[] = [
  { id: 'general', label: 'General', icon: 'sliders', blurb: 'Startup, sessions and defaults.', keywords: '' },
  { id: 'appearance', label: 'Appearance', icon: 'palette', blurb: 'Fonts, cursor, window and effects.', keywords: '' },
  { id: 'themes', label: 'Themes', icon: 'sparkles', blurb: 'Pick, edit, import and export colour themes.', keywords: 'theme colour color palette scheme import export windows terminal editor dark light', special: true },
  { id: 'terminal', label: 'Terminal', icon: 'terminal', blurb: 'Scrollback, input, clipboard and rendering.', keywords: '' },
  { id: 'persian', label: 'Persian & RTL', icon: 'type', blurb: 'Arabic-script shaping, direction and fonts.', keywords: 'persian farsi arabic rtl bidi shaping vazirmatn digits ltr right to left' },
  { id: 'colorful', label: 'Colorful output', icon: 'wand', blurb: 'Semantic highlighting for plain command output.', keywords: '' },
  { id: 'git', label: 'Git', icon: 'gitBranch', blurb: 'Repository context, Source Control panel and diffs.', keywords: 'git source control branch commit diff repository status' },
  { id: 'profiles', label: 'Profiles', icon: 'layers', blurb: 'Shells and environments you can open.', keywords: 'profile shell powershell cmd wsl', special: true },
  { id: 'keybindings', label: 'Keybindings', icon: 'keyboard', blurb: 'Click a shortcut to record a new one.', keywords: 'keybinding shortcut hotkey keys record conflict', special: true },
  { id: 'advanced', label: 'Advanced', icon: 'code', blurb: 'Raw JSON, import / export and reset.', keywords: 'json raw import export reset backup', special: true },
  { id: 'about', label: 'About', icon: 'info', blurb: 'Version, platform and credits.', keywords: 'version credits license platform backend', special: true },
];

export interface Def {
  id: string;
  section: SectionId;
  title: string;
  desc: string;
  keywords?: string;
  render(): VNode;
  wide?: boolean;
  disabled?: boolean;
  note?: string;
}

export interface DefCtx {
  s: Settings;
  set(p: Partial<Settings>): void;
  web: boolean;
  go(section: SectionId): void;
  defaultProfileId: string;
}

const pct = (v: number): string => `${Math.round(v * 100)}%`;
const FONT_PRESETS = ['JetBrains Mono', 'Cascadia Code', 'Fira Code', 'Source Code Pro', 'Consolas', 'Menlo', 'Courier New'];
const WEIGHTS = [100, 200, 300, 400, 500, 600, 700, 800, 900].map((w) => ({ value: String(w), label: `${w} · ${['Thin', 'Extra light', 'Light', 'Regular', 'Medium', 'Semibold', 'Bold', 'Extra bold', 'Black'][w / 100 - 1]}` }));

export const HL_INFO: Record<HlCategory, { label: string; desc: string; sample: string }> = {
  errors: { label: 'Errors', desc: 'error, failed, fatal, exception, denied, panic', sample: 'error: connection refused' },
  warnings: { label: 'Warnings', desc: 'warning, deprecated, skipped, caution', sample: 'warning: deprecated option' },
  success: { label: 'Success', desc: 'success, passed, done, ok, ✓', sample: '✓ 214 tests passed' },
  urls: { label: 'URLs', desc: 'http(s) links, tinted and clickable', sample: 'https://kekenik.dev/docs' },
  paths: { label: 'File paths', desc: 'Paths and path:line:col locations', sample: 'src/app/main.ts:42:7' },
  numbers: { label: 'Numbers & versions', desc: 'Counts, sizes, durations, semver', sample: 'v1.4.2 · 312ms · 4.2 MB' },
  hashes: { label: 'Hashes', desc: 'Git commit hashes and hex ids (7–40 chars)', sample: '3f9a1c2d' },
  timestamps: { label: 'Timestamps', desc: 'ISO dates and clock times, shown muted', sample: '2026-03-14T09:41:27Z' },
  ips: { label: 'IP addresses', desc: 'IPv4 and IPv6, with ports', sample: '192.168.1.14:8080' },
  strings: { label: 'Quoted strings', desc: '"double", \'single\' and `backtick` strings', sample: '"hello world"' },
  flags: { label: 'Command flags', desc: '--long and -s options', sample: '--watch --port=8080' },
  jsonKeys: { label: 'JSON keys', desc: 'Keys in JSON output', sample: '"level": "info"' },
  envVars: { label: 'Environment variables', desc: '$VAR, ${VAR}, %VAR% and $env:VAR', sample: '$HOME ${PORT}' },
  http: { label: 'HTTP status codes', desc: '2xx green, 3xx blue, 4xx yellow, 5xx red', sample: 'GET /api 404' },
  diff: { label: 'Diff lines', desc: 'Lines that start with + or −, and @@ hunks', sample: '+ added line' },
  persian: { label: 'Persian / Arabic words', desc: 'A gentle accent tint for RTL script', sample: 'سلام دنیا' },
};

/** All searchable rows of the simple sections. Order = display order. */
export function buildDefs(c: DefCtx): Def[] {
  const { s, set } = c;
  const hl = s.highlight;
  const profiles = visibleProfiles();
  const theme = globalTheme();
  const palette = highlightPalette(theme, s.vibrantAnsi, hl);
  const fx = resolveFx(s);
  const d = (def: Def): Def => def;
  const list: Def[] = [
    // ───────── General
    d({ id: 'defaultProfile', section: 'general', title: 'Default profile', desc: 'Opened by new tabs and the + button.', keywords: 'shell startup',
      render: () => <Select label="Default profile" value={c.defaultProfileId} options={profiles.map((p) => ({ value: p.id, label: p.name }))} onChange={(v) => { setDefaultProfile(v); set({ profileId: v }); }} /> }),
    d({ id: 'startupMode', section: 'general', title: 'On startup', desc: 'Clean opens one new tab in your default profile. Restore reopens the tabs and panes you had.', keywords: 'startup session restore clean fresh workspace tabs',
      render: () => <Select label="On startup" value={s.startupMode} options={[{ value: 'clean', label: 'Open a clean session' }, { value: 'restore', label: 'Restore previous session' }]} onChange={(v) => { set({ startupMode: v }); flushSettings(); }} /> }),
    d({ id: 'restoreScrollback', section: 'general', title: 'Restore scrollback', desc: 'Also bring back the last 500 lines of every pane.', keywords: 'history',
      render: () => <Switch label="Restore scrollback" on={s.restoreScrollback} onChange={(v) => set({ restoreScrollback: v })} />, disabled: s.startupMode !== 'restore' }),
    d({ id: 'confirmClose', section: 'general', title: 'Confirm on close', desc: 'Ask before closing a window with running processes.', keywords: 'quit exit warning',
      render: () => <Switch label="Confirm on close" on={s.confirmClose} onChange={(v) => set({ confirmClose: v })} />, note: c.web ? 'Enforced by the desktop app; the web preview has no real processes.' : undefined }),
    d({ id: 'notifyLongCommands', section: 'general', title: 'Notify when long commands finish', desc: 'Flashes the taskbar button and shows a green / red badge on it when a long command ends while the window is in the background. Background tabs get a ✓ / ✗ badge.', keywords: 'notification taskbar flash badge toast finished done',
      render: () => <Switch label="Notify when long commands finish" on={s.notifyLongCommands} onChange={(v) => set({ notifyLongCommands: v })} />, note: c.web ? 'Taskbar flash and badge need the desktop app; tab badges work here.' : undefined }),
    d({ id: 'longCommandSeconds', section: 'general', title: 'Long command threshold', desc: 'Only commands that ran at least this long notify you.', keywords: 'notification seconds duration threshold',
      render: () => <Select label="Long command threshold" value={String(s.longCommandSeconds)} width={180} options={[{ value: '0', label: 'Every command' }, { value: '5', label: '5 seconds' }, { value: '10', label: '10 seconds' }, { value: '30', label: '30 seconds' }, { value: '60', label: '1 minute' }, { value: '300', label: '5 minutes' }]} onChange={(v) => set({ longCommandSeconds: Number(v) })} /> }),
    d({ id: 'taskbarProgress', section: 'general', title: 'Taskbar progress while a command runs', desc: 'Shows an indeterminate progress bar on the taskbar button while a command runs in an unfocused window.', keywords: 'taskbar progress busy indicator',
      render: () => <Switch label="Taskbar progress while a command runs" on={s.taskbarProgress && !c.web} disabled={c.web} onChange={(v) => set({ taskbarProgress: v })} />, disabled: c.web, note: c.web ? 'Desktop app only.' : undefined }),
    d({ id: 'osc52Write', section: 'general', title: 'Let programs set the clipboard (OSC 52)', desc: 'Allows tools such as tmux or vim over SSH to copy into your clipboard. Limited to 100 KB per copy. Programs can never read your clipboard.', keywords: 'osc 52 clipboard remote copy ssh tmux security',
      render: () => <Switch label="Let programs set the clipboard (OSC 52)" on={s.osc52Write} onChange={(v) => set({ osc52Write: v })} /> }),
    d({ id: 'shellIntegration', section: 'general', title: 'Shell integration', desc: 'Lets PowerShell, cmd and bash report their folder and command status (Git info, tab titles). Applies to new sessions.', keywords: 'osc 133 prompt cwd powershell bash zsh',
      render: () => <Switch label="Shell integration" on={s.shellIntegration && !c.web} disabled={c.web} onChange={(v) => set({ shellIntegration: v })} />, disabled: c.web, note: c.web ? 'Desktop app only.' : undefined }),
    d({ id: 'explorerIntegration', section: 'general', title: 'Windows Explorer integration', desc: 'Adds “Open Kekenik Terminal here” to the right-click menu of folders, drive roots and folder backgrounds. Current user only, no admin rights.', keywords: 'context menu right click registry open here explorer',
      render: () => <ExplorerIntegrationControl web={c.web} />, disabled: c.web, note: c.web ? 'Available in the Windows desktop app.' : undefined }),
    d({ id: 'explorerAutoRepair', section: 'general', title: 'Repair Explorer entry after moving the app', desc: 'If you move this portable folder, the Explorer entry is silently pointed at the new location on the next start.', keywords: 'move relocate fix registry context menu',
      render: () => <Switch label="Repair Explorer entry after moving the app" on={s.explorerAutoRepair && !c.web} disabled={c.web} onChange={(v) => set({ explorerAutoRepair: v })} />, disabled: c.web }),
    d({ id: 'startDirectory', section: 'general', title: 'Start directory', desc: 'Working directory for new sessions. Empty = the profile’s own.', keywords: 'cwd folder path home',
      render: () => <TextInput label="Start directory" mono value={s.startDirectory} placeholder="e.g. C:\Projects or ~" onChange={(v) => set({ startDirectory: v })} width={280} /> }),
    d({ id: 'newTabDirectory', section: 'general', title: 'New tab directory', desc: 'Where new tabs, splits and the + menu start. Explorer “open here” requests always win.', keywords: 'cwd current directory inherit split duplicate home',
      render: () => <Select label="New tab directory" value={s.newTabDirectory} options={[{ value: 'inherit', label: 'Current directory of the focused pane' }, { value: 'profile', label: 'Profile starting directory' }, { value: 'home', label: 'Home folder' }]} onChange={(v) => set({ newTabDirectory: v })} /> }),
    d({ id: 'showCwdInStatusBar', section: 'general', title: 'Show directory in status bar', desc: 'A compact breadcrumb of the focused pane’s folder. Click it to copy the full path.', keywords: 'cwd path breadcrumb chip',
      render: () => <Switch label="Show directory in status bar" on={s.showCwdInStatusBar} onChange={(v) => set({ showCwdInStatusBar: v })} /> }),
    d({ id: 'tabTitleFromCwd', section: 'general', title: 'Tab title from directory', desc: 'When the shell sets no title, name the tab after the current folder.', keywords: 'tab title folder name',
      render: () => <Switch label="Tab title from directory" on={s.tabTitleFromCwd} onChange={(v) => set({ tabTitleFromCwd: v })} /> }),
    d({ id: 'language', section: 'general', title: 'Language', desc: 'Interface language. More languages will follow.', keywords: 'locale',
      render: () => <Select label="Language" value="en" disabled options={[{ value: 'en', label: 'English' }]} onChange={() => undefined} width={180} /> }),
    d({ id: 'updates', section: 'general', title: 'Updates', desc: 'Check whether a newer version is available.', keywords: 'upgrade version',
      render: () => <button type="button" class="btn-ghost is-sm" disabled>Check for updates</button>, note: 'Available in the desktop app.' }),

    // ───────── Appearance
    d({ id: 'theme', section: 'appearance', title: 'Theme', desc: `Currently “${theme.name}”. Hover a card in Themes to preview it live.`, keywords: 'color colour scheme dark light',
      render: () => (
        <span class="k-inline">
          <Select label="Theme" value={s.themeId} width={200} options={allThemes().map((t) => ({ value: t.id, label: t.name }))} onChange={(v) => set({ themeId: v })} />
          <button type="button" class="btn-ghost is-sm" onClick={() => c.go('themes')}>Browse…</button>
        </span>) }),
    d({ id: 'density', section: 'appearance', title: 'UI density', desc: 'Spacing of tabs, menus and the status bar.', keywords: 'compact comfortable spacing',
      render: () => <Segmented label="UI density" value={s.density} onChange={(v) => set({ density: v })} options={[{ value: 'comfortable', label: 'Comfortable' }, { value: 'compact', label: 'Compact' }]} /> }),
    d({ id: 'fontFamily', section: 'appearance', title: 'Font family', desc: 'Any installed monospace font. Persian glyphs and Nerd symbols always fall back to the bundled fonts.', keywords: 'typeface type',
      wide: true, render: () => (
        <div class="k-stack">
          <TextInput label="Font family" mono value={s.fontFamily} onChange={(v) => set({ fontFamily: v })} width={320} />
          <div class="k-chips">{FONT_PRESETS.map((f) => <button key={f} type="button" class={`k-pill ${s.fontFamily === f ? 'is-on' : ''}`} style={`font-family:'${f}', monospace`} onClick={() => set({ fontFamily: f })}>{f}</button>)}</div>
        </div>) }),
    d({ id: 'fontSize', section: 'appearance', title: 'Font size', desc: 'Terminal text size in pixels. Ctrl +/− and Ctrl 0 also work.', keywords: 'zoom text',
      render: () => <span class="k-inline"><Slider label="Font size" value={s.fontSize} min={9} max={28} onChange={(v) => set({ fontSize: v })} format={(v) => `${v}`} /><Stepper label="Font size" value={s.fontSize} min={9} max={28} unit="px" onChange={(v) => set({ fontSize: v })} /></span> }),
    d({ id: 'fontWeight', section: 'appearance', title: 'Font weight', desc: 'Weight of regular text.', keywords: 'thin light regular',
      render: () => <Select label="Font weight" width={200} value={String(s.fontWeight)} options={WEIGHTS} onChange={(v) => set({ fontWeight: +v })} /> }),
    d({ id: 'fontWeightBold', section: 'appearance', title: 'Bold weight', desc: 'Weight used for bold text.', keywords: 'strong',
      render: () => <Select label="Bold weight" width={200} value={String(s.fontWeightBold)} options={WEIGHTS} onChange={(v) => set({ fontWeightBold: +v })} /> }),
    d({ id: 'lineHeight', section: 'appearance', title: 'Line height', desc: 'Vertical rhythm of the grid.', keywords: 'spacing leading',
      render: () => <Slider label="Line height" value={s.lineHeight} min={1} max={1.8} step={0.05} onChange={(v) => set({ lineHeight: +v.toFixed(2) })} format={(v) => v.toFixed(2)} /> }),
    d({ id: 'letterSpacing', section: 'appearance', title: 'Letter spacing', desc: 'Extra pixels between characters.', keywords: 'tracking',
      render: () => <Stepper label="Letter spacing" value={s.letterSpacing} min={-2} max={8} unit="px" onChange={(v) => set({ letterSpacing: v })} /> }),
    d({ id: 'ligatures', section: 'appearance', title: 'Ligatures', desc: 'Join sequences like => != >= -> into single glyphs (needs a font with ligatures — JetBrains Mono has them).', keywords: 'font calt',
      render: () => <Switch label="Ligatures" on={s.ligatures} onChange={(v) => set({ ligatures: v })} /> }),
    d({ id: 'cursorStyle', section: 'appearance', title: 'Cursor style', desc: 'Shape of the text cursor.', keywords: 'caret bar block underline',
      render: () => <Segmented label="Cursor style" value={s.cursorStyle} onChange={(v) => set({ cursorStyle: v })} options={[{ value: 'bar', label: 'Bar' }, { value: 'block', label: 'Block' }, { value: 'underline', label: 'Underline' }]} /> }),
    d({ id: 'cursorBlink', section: 'appearance', title: 'Cursor blink', desc: 'Blink the cursor while the window is focused.', keywords: 'caret',
      render: () => <Switch label="Cursor blink" on={s.cursorBlink} onChange={(v) => set({ cursorBlink: v })} /> }),
    d({ id: 'cursorBlinkStopSec', section: 'appearance', title: 'Stop blinking when idle', desc: 'Freeze the cursor N seconds after your last keystroke. 0 keeps it blinking.', keywords: 'caret idle battery',
      render: () => <Stepper label="Stop blinking after" value={s.cursorBlinkStopSec} min={0} max={600} step={5} unit="s" disabled={!s.cursorBlink} onChange={(v) => set({ cursorBlinkStopSec: v })} />, disabled: !s.cursorBlink }),
    d({ id: 'cursorColor', section: 'appearance', title: 'Cursor colour', desc: 'Overrides the theme’s cursor colour.', keywords: 'caret color',
      render: () => <ColorField label="Cursor colour" value={s.cursorColor} emptyLabel="Theme" onChange={(v) => set({ cursorColor: v })} onClear={() => set({ cursorColor: '' })} /> }),
    d({ id: 'windowOpacity', section: 'appearance', title: 'Window opacity', desc: 'Transparency of the terminal background.', keywords: 'transparent alpha acrylic',
      render: () => <Slider label="Window opacity" value={s.windowOpacity} min={0.5} max={1} step={0.01} onChange={(v) => set({ windowOpacity: +v.toFixed(2) })} format={pct} /> }),
    d({ id: 'backgroundBlur', section: 'appearance', title: 'Background blur', desc: 'Blur the desktop behind a translucent window.', keywords: 'acrylic mica vibrancy',
      render: () => <Switch label="Background blur" on={s.backgroundBlur && !c.web} disabled={c.web} onChange={(v) => set({ backgroundBlur: v })} />, disabled: c.web, note: c.web ? 'Needs native window effects — available in the desktop app only.' : undefined }),
    d({ id: 'panePadding', section: 'appearance', title: 'Pane padding', desc: 'Breathing room around the terminal text.', keywords: 'margin gap',
      render: () => <Slider label="Pane padding" value={s.panePadding} min={0} max={32} onChange={(v) => set({ panePadding: v })} format={(v) => `${v}px`} /> }),
    d({ id: 'showPaneTitles', section: 'appearance', title: 'Pane headers', desc: 'Always show the title bar above each pane when split.', keywords: 'title',
      render: () => <Switch label="Pane headers" on={s.showPaneTitles} onChange={(v) => set({ showPaneTitles: v })} /> }),
    d({ id: 'unfocusedOpacity', section: 'appearance', title: 'Dim unfocused panes', desc: 'Text opacity of panes that do not have focus.', keywords: 'split inactive',
      render: () => <Slider label="Unfocused pane opacity" value={s.unfocusedOpacity} min={0.5} max={1} step={0.01} onChange={(v) => set({ unfocusedOpacity: +v.toFixed(2) })} format={pct} /> }),
    d({ id: 'tabBar', section: 'appearance', title: 'Tab bar', desc: 'Keep tabs visible, or hide them while only one tab is open.', keywords: 'tabs position',
      render: () => <Segmented label="Tab bar" value={s.tabBar} onChange={(v) => set({ tabBar: v })} options={[{ value: 'top', label: 'Always show' }, { value: 'auto', label: 'Hide when single' }]} /> }),
    d({ id: 'roundedCorners', section: 'appearance', title: 'Rounded corners', desc: 'Soft corners on windows, menus and controls.', keywords: 'radius',
      render: () => <Switch label="Rounded corners" on={s.roundedCorners} onChange={(v) => set({ roundedCorners: v })} /> }),
    d({ id: 'cornerStyle', section: 'appearance', title: 'Window corners', desc: 'Auto uses the native rounded corners of Windows 11 and smooth corners drawn by Kekenik on Windows 10. Square gives a classic window with the native shadow. Applies immediately.', keywords: 'rounded square radius shadow border window frame',
      note: c.web ? 'Shown in the desktop app window.' : undefined,
      render: () => <Segmented label="Window corners" value={s.cornerStyle} onChange={(v) => set({ cornerStyle: v })} options={[{ value: 'auto', label: 'Auto' }, { value: 'rounded', label: 'Rounded' }, { value: 'square', label: 'Square' }]} /> }),
    d({ id: 'effects', section: 'appearance', title: 'Effects level', desc: 'Glass blur, glows, grain and animation. Auto drops to Minimal on reduced-motion, low battery or when the window is hidden.', keywords: 'animation performance blur battery motion',
      wide: true, note: s.effects === 'auto' ? `Auto is using “${fx}” right now.` : undefined,
      render: () => <Segmented label="Effects level" value={s.effects} onChange={(v) => set({ effects: v })} options={[{ value: 'full', label: 'Full', hint: 'Glass, glows, grain, animation' }, { value: 'balanced', label: 'Balanced', hint: 'Light blur, no glows' }, { value: 'minimal', label: 'Minimal', hint: 'Solid colours, no blur or motion' }, { value: 'auto', label: 'Auto', hint: 'Adapts to your device' }]} /> }),

    // ───────── Terminal
    d({ id: 'scrollback', section: 'terminal', title: 'Scrollback lines', desc: `History kept per pane (max 100,000). ≈ ${Math.max(1, Math.round((s.scrollback * 120 * 12) / 1048576))} MB per pane at 120 columns, allocated only as lines arrive — lower it on weak machines.`, keywords: 'history buffer memory',
      render: () => (
        <div class="k-inline">
          <Stepper label="Scrollback lines" value={s.scrollback} min={100} max={100000} step={1000} onChange={(v) => set({ scrollback: v })} />
          <button class="k-chipbtn" onClick={() => runCommand('terminal.clearBuffer')}>Clear now</button>
        </div>
      ) }),
    d({ id: 'screenReaderMode', section: 'terminal', title: 'Screen reader support', desc: 'Exposes terminal output to assistive technology. Adds DOM overhead, so keep it off unless you use a screen reader.', keywords: 'accessibility aria narrator nvda a11y',
      render: () => <Switch label="Screen reader support" on={s.screenReaderMode} onChange={(v) => set({ screenReaderMode: v })} /> }),
    d({ id: 'guardWinGetCommandNotFound', section: 'terminal', title: 'PowerShell compatibility guard', desc: 'Skips only the WinGet/PowerToys ‘command not found’ module line in your PowerShell profile to avoid a crash; everything else in your profile loads normally. Auto behaves like On. Applies to new sessions.', keywords: 'powershell pwsh winget crash command not found suggestions profile module 800706BA',
      disabled: c.web, note: c.web ? 'Desktop app only.' : undefined,
      render: () => <Segmented label="PowerShell compatibility guard" value={s.guardWinGetCommandNotFound} disabled={c.web} onChange={(v) => set({ guardWinGetCommandNotFound: v })} options={[{ value: 'auto', label: 'Auto' }, { value: 'on', label: 'On' }, { value: 'off', label: 'Off' }]} /> }),
    d({ id: 'scrollSensitivity', section: 'terminal', title: 'Scroll sensitivity', desc: 'Mouse-wheel speed multiplier.', keywords: 'wheel speed',
      render: () => <Slider label="Scroll sensitivity" value={s.scrollSensitivity} min={0.2} max={4} step={0.1} onChange={(v) => set({ scrollSensitivity: +v.toFixed(1) })} format={(v) => `${v.toFixed(1)}×`} /> }),
    d({ id: 'fastScrollModifier', section: 'terminal', title: 'Fast-scroll modifier', desc: 'Hold this key while scrolling to move faster.', keywords: 'wheel alt ctrl shift',
      render: () => <Segmented label="Fast-scroll modifier" value={s.fastScrollModifier} onChange={(v) => set({ fastScrollModifier: v })} options={[{ value: 'alt', label: 'Alt' }, { value: 'ctrl', label: 'Ctrl' }, { value: 'shift', label: 'Shift' }, { value: 'none', label: 'Off' }]} /> }),
    d({ id: 'fastScrollSensitivity', section: 'terminal', title: 'Fast-scroll speed', desc: 'Multiplier applied while the modifier is held.', keywords: 'wheel',
      render: () => <Slider label="Fast-scroll speed" value={s.fastScrollSensitivity} min={2} max={20} onChange={(v) => set({ fastScrollSensitivity: v })} format={(v) => `${v}×`} disabled={s.fastScrollModifier === 'none'} />, disabled: s.fastScrollModifier === 'none' }),
    d({ id: 'bell', section: 'terminal', title: 'Bell', desc: 'What happens when a program rings the terminal bell.', keywords: 'beep sound flash',
      render: () => <Segmented label="Bell" value={s.bell} onChange={(v) => set({ bell: v })} options={[{ value: 'none', label: 'None' }, { value: 'visual', label: 'Visual' }, { value: 'sound', label: 'Sound' }]} /> }),
    d({ id: 'copyOnSelect', section: 'terminal', title: 'Copy on select', desc: 'Copy text to the clipboard as soon as you select it.', keywords: 'clipboard',
      render: () => <Switch label="Copy on select" on={s.copyOnSelect} onChange={(v) => set({ copyOnSelect: v })} /> }),
    d({ id: 'rightClick', section: 'terminal', title: 'Right-click', desc: 'Copy-or-paste is instant; the menu offers more actions.', keywords: 'mouse context menu paste',
      render: () => <Segmented label="Right-click behaviour" value={s.rightClick} onChange={(v) => set({ rightClick: v })} options={[{ value: 'copy-paste', label: 'Copy / paste' }, { value: 'menu', label: 'Menu' }, { value: 'paste', label: 'Paste' }]} /> }),
    d({ id: 'pasteWarnMultiline', section: 'terminal', title: 'Warn on multi-line paste', desc: 'Ask for confirmation before pasting several lines — they run immediately.', keywords: 'clipboard safety',
      render: () => <Switch label="Warn on multi-line paste" on={s.pasteWarnMultiline} onChange={(v) => set({ pasteWarnMultiline: v })} /> }),
    d({ id: 'pasteTrim', section: 'terminal', title: 'Trim trailing whitespace', desc: 'Remove spaces at the end of each pasted line.', keywords: 'clipboard',
      render: () => <Switch label="Trim trailing whitespace" on={s.pasteTrim} onChange={(v) => set({ pasteTrim: v })} /> }),
    d({ id: 'bracketedPaste', section: 'terminal', title: 'Bracketed paste', desc: 'Let shells tell pasted text from typed text. Turn off only for legacy programs.', keywords: 'clipboard',
      render: () => <Switch label="Bracketed paste" on={s.bracketedPaste} onChange={(v) => set({ bracketedPaste: v })} /> }),
    d({ id: 'wordSeparators', section: 'terminal', title: 'Word separators', desc: 'Characters that end a word on double-click selection.', keywords: 'select',
      render: () => <TextInput label="Word separators" mono value={s.wordSeparators} onChange={(v) => set({ wordSeparators: v })} width={220} /> }),
    d({ id: 'altAsMeta', section: 'terminal', title: 'Alt as Meta', desc: 'Send Alt+key as an Escape-prefixed sequence (Emacs / readline style).', keywords: 'option escape',
      render: () => <Switch label="Alt as Meta" on={s.altAsMeta} onChange={(v) => set({ altAsMeta: v })} /> }),
    d({ id: 'minimumContrast', section: 'terminal', title: 'Minimum contrast ratio', desc: 'Nudges text colours until they reach this contrast against the background. 1 = off, 4.5 = WCAG AA.', keywords: 'accessibility readable',
      render: () => <Slider label="Minimum contrast ratio" value={s.minimumContrast} min={1} max={21} step={0.5} onChange={(v) => set({ minimumContrast: v })} format={(v) => (v <= 1 ? 'Off' : `${v}:1`)} /> }),
    d({ id: 'drawBoldBright', section: 'terminal', title: 'Draw bold as bright', desc: 'Render bold text with the bright ANSI colours.', keywords: 'classic',
      render: () => <Switch label="Draw bold as bright" on={s.drawBoldBright} onChange={(v) => set({ drawBoldBright: v })} /> }),
    d({ id: 'mouseReporting', section: 'terminal', title: 'Mouse reporting', desc: 'Let full-screen programs (tmux, vim, htop) receive mouse input. Hold Shift to select text anyway; Alt+drag selects a block.', keywords: 'tui click',
      render: () => <Switch label="Mouse reporting" on={s.mouseReporting} onChange={(v) => set({ mouseReporting: v })} /> }),
    d({ id: 'smartCtrlC', section: 'terminal', title: 'Smart Ctrl+C', desc: 'Copies when text is selected; otherwise Ctrl+C interrupts the running program.', keywords: 'copy sigint interrupt',
      render: () => <Switch label="Smart Ctrl+C" on={s.smartCtrlC} onChange={(v) => set({ smartCtrlC: v })} /> }),
    d({ id: 'smartCtrlV', section: 'terminal', title: 'Ctrl+V pastes', desc: 'Off sends Ctrl+V to the program (use Ctrl+Shift+V or Shift+Insert to paste).', keywords: 'paste',
      render: () => <Switch label="Ctrl+V pastes" on={s.smartCtrlV} onChange={(v) => set({ smartCtrlV: v })} /> }),
    d({ id: 'copyTrimTrailing', section: 'terminal', title: 'Trim trailing spaces on copy', desc: 'Copies plain text only — never formatting or colours.', keywords: 'whitespace clipboard plain',
      render: () => <Switch label="Trim trailing spaces on copy" on={s.copyTrimTrailing} onChange={(v) => set({ copyTrimTrailing: v })} /> }),
    d({ id: 'middleClickPaste', section: 'terminal', title: 'Middle-click paste', desc: 'Paste the clipboard with the middle mouse button.', keywords: 'mouse wheel button',
      render: () => <Switch label="Middle-click paste" on={s.middleClickPaste} onChange={(v) => set({ middleClickPaste: v })} /> }),
    d({ id: 'linkActivation', section: 'terminal', title: 'Open links with', desc: 'URLs and file paths (path:line:col) are underlined on hover.', keywords: 'url hyperlink path ctrl click',
      render: () => <Segmented label="Open links with" value={s.linkActivation} onChange={(v) => set({ linkActivation: v })} options={[{ value: 'ctrl-click', label: 'Ctrl+Click' }, { value: 'click', label: 'Click' }]} /> }),
    d({ id: 'ctrlFFind', section: 'terminal', title: 'Ctrl+F opens find', desc: 'Full-screen programs (vim, less) keep Ctrl+F. Ctrl+Shift+F always works.', keywords: 'search find',
      render: () => <Switch label="Ctrl+F opens find" on={s.ctrlFFind} onChange={(v) => set({ ctrlFFind: v })} /> }),
    d({ id: 'rtlShaping', section: 'persian', title: 'Shape Persian & Arabic text', desc: 'Re-draws rows that contain Arabic script as real text so letters connect and words read in the right order. Copying still gives logical text.', keywords: 'rtl bidi overlay farsi',
      render: () => <Switch label="Shape Persian and Arabic text" on={s.rtlShaping} onChange={(v) => set({ rtlShaping: v })} /> }),
    d({ id: 'rtlShapeInput', section: 'persian', title: 'Shape RTL text on the input line', desc: 'Draws a matching cursor on the line you are typing. Turn off to see the raw grid while editing.', keywords: 'cursor prompt typing',
      render: () => <Switch label="Shape RTL text on the input line" on={s.rtlShapeInput} onChange={(v) => set({ rtlShapeInput: v })} /> }),
    d({ id: 'rtlParagraph', section: 'persian', title: 'Paragraph direction', desc: 'Auto follows the first strong letter. Force RTL right-aligns rows that are mostly Persian. Force LTR keeps every row left-aligned.', keywords: 'rtl ltr auto direction align Ctrl+Alt+R',
      render: () => <Segmented label="Paragraph direction" value={s.rtlParagraph} onChange={(v) => set({ rtlParagraph: v })} options={[{ value: 'auto', label: 'Auto' }, { value: 'rtl', label: 'Force RTL' }, { value: 'ltr', label: 'Force LTR' }]} /> }),
    d({ id: 'rtlDigits', section: 'persian', title: 'Digits', desc: 'Display only — what you type and copy never changes.', keywords: 'numbers farsi arabic-indic',
      render: () => <Segmented label="Digits" value={s.rtlDigits} onChange={(v) => set({ rtlDigits: v })} options={[{ value: 'keep', label: 'As typed' }, { value: 'persian', label: '۱۲۳' }, { value: 'latin', label: '123' }]} /> }),
    d({ id: 'persianFont', section: 'persian', title: 'Persian font', desc: 'Used for shaped rows. Latin letters keep your terminal font.', keywords: 'vazirmatn vazir code font family',
      render: () => <Select label="Persian font" value={s.persianFont} width={200} onChange={(v) => set({ persianFont: v })} options={[{ value: 'vazirmatn', label: 'Vazirmatn' }, { value: 'vazir-code', label: 'Vazir Code (monospace)' }, { value: 'system', label: 'System (Segoe UI / Tahoma)' }]} /> }),
    d({ id: 'rtlAltScreen', section: 'persian', title: 'Shaping in full-screen apps', desc: 'vim, htop and tmux draw on a strict grid, so shaping is off there by default.', keywords: 'alternate screen vim tmux',
      render: () => <Switch label="Shaping in full-screen apps" on={s.rtlAltScreen} onChange={(v) => set({ rtlAltScreen: v })} /> }),
    d({ id: 'rtlLegacyDom', section: 'persian', title: 'DOM renderer for RTL (legacy)', desc: 'Troubleshooting: switches xterm to its DOM renderer and disables the overlay. The browser shapes runs inside rows, but bidi order and the grid are not corrected.', keywords: 'dom renderer fallback troubleshooting',
      render: () => <Switch label="DOM renderer for RTL" on={s.rtlLegacyDom} onChange={(v) => set({ rtlLegacyDom: v })} /> }),
    d({ id: 'renderer', section: 'terminal', title: 'Renderer', desc: 'Auto uses the GPU (WebGL) when available and falls back to DOM.', keywords: 'webgl gpu dom canvas',
      render: () => <Segmented label="Renderer" value={s.renderer} onChange={(v) => set({ renderer: v })} options={[{ value: 'auto', label: 'Auto' }, { value: 'webgl', label: 'WebGL' }, { value: 'dom', label: 'DOM' }]} /> }),

    // ───────── Git
    d({ id: 'gitEnabled', section: 'git', title: 'Git integration', desc: 'Show the repository of the current directory in tabs and the status bar, and enable the Source Control panel.', keywords: 'repository source control',
      render: () => <Switch label="Git integration" on={s.gitEnabled} onChange={(v) => set({ gitEnabled: v })} /> }),
    d({ id: 'gitShowInTabs', section: 'git', title: 'Branch chip on tabs', desc: 'A small branch name with a clean / dirty / conflict dot.', keywords: 'tab chip dot',
      render: () => <Switch label="Branch chip on tabs" on={s.gitShowInTabs} disabled={!s.gitEnabled} onChange={(v) => set({ gitShowInTabs: v })} /> }),
    d({ id: 'gitShowInStatusBar', section: 'git', title: 'Git in the status bar', desc: 'Branch, ahead / behind and change counts. Click to switch branch.', keywords: 'statusbar branch switcher',
      render: () => <Switch label="Git in the status bar" on={s.gitShowInStatusBar} disabled={!s.gitEnabled} onChange={(v) => set({ gitShowInStatusBar: v })} /> }),
    d({ id: 'gitShowAheadBehind', section: 'git', title: 'Show ahead / behind', desc: 'Commits to push (↑) and to pull (↓) relative to the upstream branch.', keywords: 'upstream push pull arrows',
      render: () => <Switch label="Show ahead / behind" on={s.gitShowAheadBehind} disabled={!s.gitEnabled} onChange={(v) => set({ gitShowAheadBehind: v })} /> }),
    d({ id: 'gitRefreshOnFocus', section: 'git', title: 'Refresh when the window gains focus', desc: 'Git status is refreshed on events only (finished commands, focus, tab switches) — never on a timer.', keywords: 'focus refresh events',
      render: () => <Switch label="Refresh on focus" on={s.gitRefreshOnFocus} disabled={!s.gitEnabled} onChange={(v) => set({ gitRefreshOnFocus: v })} /> }),
    d({ id: 'gitMaxFiles', section: 'git', title: 'Maximum files listed', desc: 'Large repositories are capped; the panel shows “+N more”.', keywords: 'limit large repo performance',
      render: () => <Stepper label="Maximum files listed" value={s.gitMaxFiles} min={100} max={20000} step={100} disabled={!s.gitEnabled} onChange={(v) => set({ gitMaxFiles: v })} /> }),
    d({ id: 'gitDiffMode', section: 'git', title: 'Default diff layout', desc: 'Unified shows one column; Side by side shows old and new next to each other.', keywords: 'diff unified split side by side',
      render: () => <Segmented label="Default diff layout" value={s.gitDiffMode} onChange={(v) => set({ gitDiffMode: v })} options={[{ value: 'unified', label: 'Unified' }, { value: 'split', label: 'Side by side' }]} /> }),
    d({ id: 'gitIgnoreSubmodules', section: 'git', title: 'Ignore submodules', desc: 'Skip submodule changes when computing status (faster in big super-projects).', keywords: 'submodule',
      render: () => <Switch label="Ignore submodules" on={s.gitIgnoreSubmodules} disabled={!s.gitEnabled} onChange={(v) => set({ gitIgnoreSubmodules: v })} /> }),
    d({ id: 'gitPath', section: 'git', title: 'Path to git executable', desc: 'Leave empty to use git from PATH. Used by the desktop app.', keywords: 'git.exe binary path',
      render: () => <TextInput label="Path to git executable" value={s.gitPath} mono width={300} placeholder="C:\\Program Files\\Git\\cmd\\git.exe" onChange={(v) => set({ gitPath: v })} /> }),

    // ───────── Colorful output
    d({ id: 'hlEnabled', section: 'colorful', title: 'Colorful output', desc: 'Tints errors, paths, numbers, URLs and more in plain output. Never overrides colours a program set itself, and stays off in full-screen apps.', keywords: 'highlight semantic syntax',
      render: () => <Switch label="Colorful output" on={hl.enabled} onChange={(v) => set({ highlight: { ...hl, enabled: v } })} /> }),
    d({ id: 'hlIntensity', section: 'colorful', title: 'Intensity', desc: 'Subtle blends toward the text colour; Vivid uses the full palette.', keywords: 'strength saturation',
      render: () => <Segmented label="Intensity" value={hl.intensity} disabled={!hl.enabled} onChange={(v) => set({ highlight: { ...hl, intensity: v } })} options={[{ value: 'subtle', label: 'Subtle' }, { value: 'normal', label: 'Normal' }, { value: 'vivid', label: 'Vivid' }]} />, disabled: !hl.enabled }),
    d({ id: 'vibrantAnsi', section: 'colorful', title: 'Vibrant ANSI', desc: 'Boost the saturation of the 16 ANSI colours by about 10 % for the current theme. Computed — turn it off to return to the original palette.', keywords: 'saturation boost palette',
      render: () => <Switch label="Vibrant ANSI" on={s.vibrantAnsi} onChange={(v) => set({ vibrantAnsi: v })} /> }),
    ...HL_CATEGORIES.map((cat): Def => ({
      id: `hl-${cat}`, section: 'colorful', title: HL_INFO[cat].label, desc: HL_INFO[cat].desc, keywords: `highlight ${cat}`,
      disabled: !hl.enabled,
      render: () => (
        <span class="k-inline">
          <code class="hl-sample" style={`color:${palette[cat] ?? palette.errors}`}>{HL_INFO[cat].sample}</code>
          <ColorField label={`${HL_INFO[cat].label} colour`} value={hl.colors[cat] ?? ''} emptyLabel="Theme" onChange={(v) => set({ highlight: { ...hl, colors: { ...hl.colors, [cat]: v } } })}
            onClear={() => { const { [cat]: _r, ...rest } = hl.colors; set({ highlight: { ...hl, colors: rest } }); }} />
          <Switch label={HL_INFO[cat].label} on={hl.categories[cat]} disabled={!hl.enabled} onChange={(v) => set({ highlight: { ...hl, categories: { ...hl.categories, [cat]: v } } })} />
        </span>),
    })),
  ];
  return list;
}
