import { ensureContrast, mix, rgba } from './color';

/** Theme model: terminal palette + UI tokens + accent gradient (+ optional vibrancy). */
export interface TerminalColors {
  background: string;
  foreground: string;
  cursor: string;
  cursorAccent: string;
  selectionBackground: string;
  /** 16 entries: black…white, then bright black…bright white. */
  ansi: string[];
}

export interface UiTokens {
  bg0: string; bg1: string; bg2: string; bg3: string;
  surface: string; surfaceHover: string; surfaceActive: string; glass: string;
  border: string; borderStrong: string;
  text0: string; text1: string; text2: string; text3: string;
  accent: string; accent2: string; accent3: string;
  success: string; warn: string; danger: string; info: string;
}

export interface Theme {
  id: string;
  name: string;
  type: 'dark' | 'light';
  terminal: TerminalColors;
  ui: UiTokens;
  accent: { from: string; to: string; via?: string };
  vibrancy?: { opacity: number };
  /** Custom (user-made) themes are editable; built-ins are not. */
  custom?: boolean;
}

export const ANSI_NAMES = ['Black', 'Red', 'Green', 'Yellow', 'Blue', 'Magenta', 'Cyan', 'White', 'Bright black', 'Bright red', 'Bright green', 'Bright yellow', 'Bright blue', 'Bright magenta', 'Bright cyan', 'Bright white'] as const;

/** Chrome tokens are computed from the hand-tuned terminal palette so UI and terminal always agree. */
export function deriveUi(type: 'dark' | 'light', t: TerminalColors, accent: Theme['accent']): UiTokens {
  const dark = type === 'dark';
  const bg = t.background, fg = t.foreground;
  const a = t.ansi;
  const via = accent.via ?? accent.from;
  return {
    bg0: dark ? mix(bg, '#000000', 0.34) : mix(bg, '#000000', 0.05),
    bg1: bg,
    bg2: mix(bg, fg, dark ? 0.055 : 0.035),
    bg3: mix(bg, fg, dark ? 0.11 : 0.085),
    surface: rgba(fg, dark ? 0.04 : 0.035),
    surfaceHover: rgba(fg, dark ? 0.08 : 0.07),
    surfaceActive: rgba(fg, dark ? 0.12 : 0.11),
    glass: rgba(mix(bg, fg, dark ? 0.05 : 0.02), dark ? 0.72 : 0.8),
    border: rgba(fg, dark ? 0.1 : 0.11),
    borderStrong: rgba(fg, dark ? 0.22 : 0.22),
    text0: dark ? mix(fg, '#ffffff', 0.3) : mix(fg, '#000000', 0.25),
    text1: mix(fg, bg, 0.1),
    text2: ensureContrast(mix(fg, bg, dark ? 0.4 : 0.36), bg, 4.3),
    text3: ensureContrast(mix(fg, bg, dark ? 0.62 : 0.58), bg, 2.7),
    accent: accent.from, accent2: via, accent3: accent.to,
    success: dark ? a[10] : a[2], warn: dark ? a[11] : a[3], danger: dark ? a[9] : a[1], info: dark ? a[12] : a[4],
  };
}

function def(id: string, name: string, type: 'dark' | 'light', bg: string, fg: string, cursor: string, ansi: string, accent: [string, string, string], selection?: string): Theme {
  const list = ansi.trim().split(/\s+/);
  const terminal: TerminalColors = {
    background: bg, foreground: fg, cursor, cursorAccent: bg,
    selectionBackground: selection ?? rgba(accent[0], type === 'dark' ? 0.34 : 0.24),
    ansi: list,
  };
  const acc = { from: accent[0], via: accent[1], to: accent[2] };
  return { id, name, type, terminal, ui: deriveUi(type, terminal, acc), accent: acc };
}

export const kekenikMidnight = def('kekenik-midnight', 'Kekenik Midnight', 'dark', '#0c0e16', '#d6dcf5', '#ff7ac6',
  '#1b1e2e #ff6b81 #7ee787 #ffd479 #6ea8ff #c792ff #5ce1e6 #c9d1ef #3a3f5c #ff8fa3 #a6f3a1 #ffe29a #93bcff #dcb3ff #8df0f2 #ffffff',
  ['#7c5cff', '#5ce1e6', '#ff7ac6'], 'rgba(124, 92, 255, 0.35)');

export const themes: Theme[] = [
  kekenikMidnight,
  def('kekenik-aurora', 'Kekenik Aurora', 'dark', '#06181d', '#d6f1ef', '#ff5fd2',
    '#0f2a30 #ff6f91 #5df2b0 #ffd37a #5aa9ff #ff6ad5 #2ee6e0 #cfe8e6 #3f6870 #ff93ad #8affc8 #ffe3a0 #8cc4ff #ff92e2 #6ff5f0 #f4ffff',
    ['#1fd1c4', '#5a8cff', '#ff4fc8'], 'rgba(255, 95, 210, 0.28)'),
  def('kekenik-dawn', 'Kekenik Dawn', 'light', '#fbf8f4', '#2b2f45', '#7c4dff',
    '#2b2f45 #c42b4b #1b7f46 #946400 #2c5bcc #8638cc #0c7686 #6b7192 #5d6385 #d9344f #1f8f50 #a06c00 #3b68dd #9744dc #0e8597 #1d2136',
    ['#6d4aff', '#2f9bdc', '#ff5fa8']),
  def('catppuccin-mocha', 'Catppuccin Mocha', 'dark', '#1e1e2e', '#cdd6f4', '#f5e0dc',
    '#45475a #f38ba8 #a6e3a1 #f9e2af #89b4fa #f5c2e7 #94e2d5 #bac2de #6c7086 #f7a1b8 #b9eeb4 #fbebc5 #a3c6fc #f8d4ee #aeece1 #e4e9fb',
    ['#cba6f7', '#89b4fa', '#f5c2e7']),
  def('catppuccin-latte', 'Catppuccin Latte', 'light', '#eff1f5', '#4c4f69', '#dc8a78',
    '#4c4f69 #d20f39 #2f8a1c #b86e00 #1e66f5 #c24cb0 #137f86 #7c7f93 #6c6f85 #e03a54 #359023 #c47a05 #4a7bf7 #d35fc2 #1b8f97 #3c3f55',
    ['#8839ef', '#1e66f5', '#ea76cb']),
  def('tokyo-night', 'Tokyo Night', 'dark', '#1a1b26', '#c0caf5', '#c0caf5',
    '#32344a #f7768e #9ece6a #e0af68 #7aa2f7 #bb9af7 #7dcfff #a9b1d6 #5a6089 #ff899d #b2e37c #f0c27f #8fb4ff #cdb0ff #94dcff #d5dbf7',
    ['#7aa2f7', '#7dcfff', '#bb9af7']),
  def('tokyo-night-storm', 'Tokyo Night Storm', 'dark', '#24283b', '#c8d0f7', '#c0caf5',
    '#3b4261 #f7768e #9ece6a #e0af68 #7aa2f7 #bb9af7 #7dcfff #a9b1d6 #636da6 #ff899d #b2e37c #f0c27f #8fb4ff #cdb0ff #94dcff #d9defa',
    ['#7aa2f7', '#2ac3de', '#ff9e64']),
  def('dracula', 'Dracula', 'dark', '#282a36', '#f8f8f2', '#f8f8f2',
    '#21222c #ff5555 #50fa7b #f1fa8c #bd93f9 #ff79c6 #8be9fd #f8f8f2 #6272a4 #ff6e6e #69ff94 #ffffa5 #d6acff #ff92df #a4ffff #ffffff',
    ['#bd93f9', '#8be9fd', '#ff79c6'], 'rgba(189, 147, 249, 0.3)'),
  def('nord', 'Nord', 'dark', '#2e3440', '#d8dee9', '#88c0d0',
    '#3b4252 #d06f79 #a3be8c #ebcb8b #81a1c1 #b48ead #88c0d0 #e5e9f0 #5c6880 #e08892 #b4cf9d #f3d99f #94b3d1 #c6a0c0 #8fbcbb #eceff4',
    ['#88c0d0', '#81a1c1', '#b48ead']),
  def('gruvbox-dark', 'Gruvbox Dark', 'dark', '#282828', '#ebdbb2', '#fe8019',
    '#3c3836 #e8473c #aaa31f #e6a822 #5f9fa1 #c4749a #7bb07c #a89984 #7c6f64 #fb5b4a #b8bb26 #fabd2f #83a598 #d3869b #8ec07c #ebdbb2',
    ['#fabd2f', '#fe8019', '#d3869b']),
  def('rose-pine', 'Rosé Pine', 'dark', '#191724', '#e0def4', '#e0def4',
    '#26233a #eb6f92 #5fb3a1 #f6c177 #9ccfd8 #c4a7e7 #ebbcba #e0def4 #6e6a86 #f1819f #7cc7b6 #f9d093 #b3dde4 #d4bdee #f1cdcb #f4f2ff',
    ['#c4a7e7', '#9ccfd8', '#ebbcba']),
  def('one-dark', 'One Dark', 'dark', '#282c34', '#b6bdca', '#528bff',
    '#3f4451 #e06c75 #98c379 #e5c07b #61afef #c678dd #56b6c2 #dcdfe4 #5c6370 #ef7a84 #a9d58a #f0cf90 #74bcff #d78bec #6ac8d4 #ffffff',
    ['#61afef', '#56b6c2', '#c678dd']),
  def('solarized-dark', 'Solarized Dark', 'dark', '#002b36', '#bccbcb', '#d33682',
    '#073642 #e0413e #859900 #b58900 #2e95dc #d33682 #2aa198 #eee8d5 #657b83 #f0524f #a3b800 #d9a400 #4aa8f0 #ee5a9c #3fc4b8 #fdf6e3',
    ['#268bd2', '#2aa198', '#d33682']),
  def('everforest', 'Everforest', 'dark', '#2d353b', '#d3c6aa', '#a7c080',
    '#475258 #e67e80 #a7c080 #dbbc7f #7fbbb3 #d699b6 #83c092 #d3c6aa #7a8478 #f08b8d #b5cf8d #e9ca8c #8dc9c0 #e5a8c4 #92d1a0 #e6dabf',
    ['#a7c080', '#83c092', '#dbbc7f']),
  def('kanagawa', 'Kanagawa', 'dark', '#1f1f28', '#dcd7ba', '#c8c093',
    '#16161d #e0575a #8ba97d #cfae73 #7e9cd8 #a08cc4 #6fa497 #c8c093 #727169 #f0686a #98bb6c #e6c384 #8fbfd8 #b5a2d8 #84b8ae #dcd7ba',
    ['#7e9cd8', '#7fb4ca', '#e6c384'], 'rgba(126, 156, 216, 0.3)'),
  def('synthwave-84', "Synthwave '84", 'dark', '#262335', '#f0eaff', '#ff7edb',
    '#34294f #fe4450 #72f1b8 #fede5d #6d9bff #ff7edb #36f9f6 #e6dcf7 #6a5f96 #ff6b75 #92ffd0 #fff08a #8fb4ff #ff9de6 #7dfffc #ffffff',
    ['#ff7edb', '#36f9f6', '#fede5d']),
];

export const defaultTheme: Theme = kekenikMidnight;
