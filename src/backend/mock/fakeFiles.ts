/** Fake working-tree file contents for the mock repository. */
export interface FileSeed { path: string; head: string | null; index: string | null; work: string | null; conflict?: boolean }

const sub = (text: string, from: string, to: string): string => {
  if (!text.includes(from)) throw new Error(`fakeFiles: missing anchor "${from}"`);
  return text.replace(from, to);
};

const TERMINAL_VIEW = `import { Terminal } from '@xterm/xterm';
import type { Backend, PtyHandle } from '../backend/types';
import { createTerminal } from './createTerminal';

export class TerminalView {
  private pty: PtyHandle | null = null;
  private exited = false;

  constructor(private readonly backend: Backend, private readonly host: HTMLElement) {}

  async startSession(): Promise<void> {
    const term = this.term;
    const pty = await this.backend.spawn({ profileId: 'pwsh', cols: term.cols, rows: term.rows });
    pty.onData((d) => term.write(d));
    this.pty = pty;
    this.exited = false;
  }

  focus(): void {
    this.term.focus();
  }

  dispose(): void {
    void this.pty?.kill();
    this.term.dispose();
  }
}
`;
const TV_INDEX = sub(TERMINAL_VIEW, 'pty.onData((d) => term.write(d));', 'pty.onData((d) => term.write(d, () => pty.ack(d.length)));');
const TV_WORK = sub(sub(TV_INDEX, '    this.pty = pty;', '    pty.onExit((code) => this.handleExit(code));\n    this.pty = pty;'), 'focus(): void {\n', 'focus(): void {\n    if (this.exited) return;\n');

const TITLEBAR = `import type { Backend } from '../backend/types';
import { TabStrip } from './TabStrip';
import { WindowControls } from './WindowControls';

export function Titlebar({ backend }: { backend: Backend }) {
  return (
    <header class="titlebar">
      <Logo />
      <TabStrip />
      <WindowControls backend={backend} />
    </header>
  );
}
`;
const TITLEBAR_WORK = sub(sub(sub(TITLEBAR, '<header class="titlebar">', '<header class="titlebar" data-tauri-drag-region>'), '<Logo />', '<LogoMark size={20} />'), "import { TabStrip }", "import { LogoMark } from './Logo';\nimport { TabStrip }");

const DESIGN = `# Design system

## Direction
Deep blue-black surfaces with a subtle aurora accent.

## Tokens
Spacing uses a 4px base. Radii are 6, 10, 14 and 20px.

## Motion
Animations are short and only run in response to input.
`;
const DESIGN_WORK = sub(sub(sub(DESIGN, 'Deep blue-black surfaces with a subtle aurora accent.', 'Deep blue-black surfaces, glass panels and a soft violet → cyan → pink aurora accent,\nused sparingly.'), 'only run in response to input.', 'only run in response to input.\nسلام! حرکت‌ها کوتاه هستند و فقط در پاسخ به ورودی کاربر اجرا می‌شوند.'), '4px base', '4 px base');

const TOKENS = `:root {
  --bg-0: #070914;
  --bg-1: #0b0e1c;
  --accent: #8b7bff;
  --accent-2: #5ce1e6;
  --accent-3: #ff7ac6;
  --r-1: 6px;
  --r-2: 10px;
  --t-fast: 120ms;
  --t-med: 180ms;
}
`;
const TOKENS_INDEX = sub(sub(TOKENS, '--accent: #8b7bff;', '--accent: #9a8cff;'), '--t-med: 180ms;', '--t-med: 180ms;\n  --t-slow: 220ms;');

const PKG = `{
  "name": "kekenik-terminal",
  "version": "0.4.0",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build"
  },
  "dependencies": {
    "@xterm/xterm": "^6.0.0",
    "preact": "^11.3.0"
  }
}
`;
const PKG_WORK = sub(sub(sub(PKG, '"version": "0.4.0"', '"version": "0.5.0"'), '"dev": "vite",', '"dev": "vite",\n    "typecheck": "tsc --noEmit",'), '"@xterm/xterm"', '"@xterm/addon-fit": "^0.11.0",\n    "@xterm/xterm"');

const DEPLOY = `param([string]$Out = 'dist')
$ErrorActionPreference = 'Stop'

npm run build
Compress-Archive -Path "$Out\\*" -DestinationPath kekenik-web.zip -Force
Write-Host "Built $Out" -ForegroundColor Green
`;

const README = `# Kekenik Terminal

A colourful, ultra-light terminal for Windows.

## Develop
\`\`\`
npm install
npm run dev
\`\`\`
`;

const CMD_HEAD = `import type { Backend } from '../backend/types';

export interface Command {
  id: string;
  title: string;
  run(): void | Promise<void>;
}

const registry = new Map<string, Command>();
`;
const CMD_WORK = `import type { Backend } from '../backend/types';

<<<<<<< HEAD
export interface Command {
  id: string;
  title: string;
  run(): void | Promise<void>;
}
=======
export interface Command {
  id: string;
  title: string;
  category: string;
  shortcuts?: string[];
  run(): void | Promise<void>;
}
>>>>>>> feat/command-palette

const registry = new Map<string, Command>();
`;

const OLD_THEME = `export const legacyTheme = {
  background: '#0b0e1c',
  foreground: '#c9d1ef',
};
`;

const PALETTE_NEW = `import { listCommands } from '../app/commands';

export function Palette() {
  const items = listCommands();
  return (
    <ul class="palette">
      {items.map((c) => <li key={c.id}>{c.title}</li>)}
    </ul>
  );
}
`;

const IDEAS = `# Ideas

- Inline image preview
- Broadcast input to all panes
- ایده: حالت تمرکز برای تب‌ها
`;

/** ~2400-line generated table: exercises the virtualised diff viewer. */
function glyphTable(): string {
  const n = 2400;
  const rows = Array.from({ length: n }, (_, i) => `    { "cp": "U+${(0xe000 + i).toString(16).toUpperCase()}", "name": "nf-glyph-${i}", "width": ${i % 7 === 0 ? 2 : 1} }${i < n - 1 ? ',' : ''}`);
  return ['{', '  "glyphs": [', ...rows, '  ]', '}', ''].join('\n');
}

export function seedFiles(): FileSeed[] {
  return [
    { path: 'src/terminal/TerminalView.ts', head: TERMINAL_VIEW, index: TV_INDEX, work: TV_WORK },
    { path: 'src/ui/Titlebar.tsx', head: TITLEBAR, index: TITLEBAR, work: TITLEBAR_WORK },
    { path: 'docs/DESIGN_SYSTEM.md', head: DESIGN, index: DESIGN, work: DESIGN_WORK },
    { path: 'src/styles/tokens.css', head: TOKENS, index: TOKENS_INDEX, work: TOKENS_INDEX },
    { path: 'package.json', head: PKG, index: PKG, work: PKG_WORK },
    { path: 'scripts/deploy.ps1', head: null, index: DEPLOY, work: DEPLOY },
    { path: 'README.md', head: README, index: README, work: README },
    { path: 'src/app/commands.ts', head: CMD_HEAD, index: CMD_HEAD, work: CMD_WORK, conflict: true },
    { path: 'src/legacy/oldTheme.ts', head: OLD_THEME, index: OLD_THEME, work: null },
    { path: 'src/ui/Palette.tsx', head: null, index: null, work: PALETTE_NEW },
    { path: 'notes/ideas.md', head: null, index: null, work: IDEAS },
    { path: 'assets/glyph-table.json', head: null, index: null, work: glyphTable() },
  ];
}

/** Files that fake history commits "touch" (their HEAD text is the base for synthetic commit diffs). */
export const EDITABLE: { path: string; text: string }[] = [
  { path: 'src/terminal/TerminalView.ts', text: TERMINAL_VIEW },
  { path: 'src/ui/Titlebar.tsx', text: TITLEBAR },
  { path: 'docs/DESIGN_SYSTEM.md', text: DESIGN },
  { path: 'src/styles/tokens.css', text: TOKENS },
  { path: 'package.json', text: PKG },
  { path: 'README.md', text: README },
  { path: 'src/app/commands.ts', text: CMD_HEAD },
];
