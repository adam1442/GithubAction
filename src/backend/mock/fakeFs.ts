/** Small in-memory POSIX-style filesystem shared by every fake shell session. */
export type FsNode =
  | { type: 'dir'; name: string; children: Map<string, FsNode>; mtime: number }
  | { type: 'file'; name: string; content: string; mtime: number; exec: boolean };

export const HOME = '/home/kekenik';
type Spec = { [name: string]: string | Spec };

const BASE_TIME = Date.UTC(2026, 2, 14, 9, 21);
const stamp = (name: string): number => {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.codePointAt(0)!) % 4_000_000;
  return BASE_TIME - h * 1000;
};

function build(name: string, spec: Spec): FsNode {
  const children = new Map<string, FsNode>();
  for (const [key, val] of Object.entries(spec)) {
    children.set(key, typeof val === 'string' ? { type: 'file', name: key, content: val, mtime: stamp(key), exec: /\.(exe|sh)$/.test(key) } : build(key, val));
  }
  return { type: 'dir', name, children, mtime: stamp(name) };
}

const README = `# Kekenik Terminal

A breathtakingly beautiful, ultra-light terminal for Windows.

- GPU rendered (WebGL)
- Persian / Arabic aware
- Git-native status bar
`;

const SEED: Spec = {
  '.bashrc': 'export PS1="\\u@\\h:\\w\\$ "\nalias ll="ls -l"\n',
  '.gitconfig': '[user]\n\tname = Kekenik\n\temail = hello@kekenik.dev\n[core]\n\teditor = code --wait\n',
  Desktop: {},
  'اسناد': {
    'گزارش.txt': 'گزارش ماهانه\nفروش این ماه ۱۲٪ بیشتر از ماه قبل بود.\n',
    'یادداشت‌ها.md': '# یادداشت‌های من\n\n- می‌خواهم ترمینال زیبا بسازم\n- نیم‌فاصله را فراموش نکن\n',
    'report-گزارش.csv': 'نام,مقدار\nفروش,۱۲۰۰\n',
  },
  Documents: {
    'notes.txt': 'Shopping list\n  - coffee\n  - mechanical keyboard\n  - more RAM\n',
    'یادداشت.txt': 'سلام دنیا!\nاین یک فایل آزمایشی برای ترمینال کِکنیک است.\nمی‌خواهم همه‌چیز زیبا باشد.\n',
    'budget.csv': 'month,income,expenses\njan,4200,3100\nfeb,4200,2950\nmar,4350,3300\n',
  },
  Downloads: { 'kekenik-setup.exe': 'MZ', 'wallpaper.png': 'PNG', 'archive.zip': 'PK' },
  Pictures: { 'aurora.png': 'PNG', 'logo.svg': '<svg/>' },
  projects: {
    'aurora-ui': {
      'package.json': '{\n  "name": "aurora-ui",\n  "version": "0.4.2"\n}\n',
      'index.ts': 'export const hello = "aurora";\n',
    },
    dotfiles: { 'init.lua': '-- neovim config\nvim.o.number = true\n', 'setup.sh': '#!/usr/bin/env bash\necho "linking dotfiles"\n' },
    'kekenik-terminal': {
      '.git': { HEAD: 'ref: refs/heads/main\n', config: '[core]\n\tbare = false\n' },
      '.gitignore': 'node_modules\ndist\n*.log\n',
      'README.md': README,
      'package.json': '{\n  "name": "kekenik-terminal",\n  "version": "0.1.0",\n  "scripts": {\n    "dev": "vite",\n    "build": "tsc --noEmit && vite build"\n  }\n}\n',
      'tsconfig.json': '{\n  "compilerOptions": { "strict": true, "target": "ES2022" }\n}\n',
      'vite.config.ts': "import { defineConfig } from 'vite';\nexport default defineConfig({ base: './' });\n",
      docs: { 'ARCHITECTURE.md': '# Architecture\n', 'DESIGN_SYSTEM.md': '# Design system\n' },
      notes: {},
      src: {
        'main.ts': "import { bootstrap } from './app/bootstrap';\nvoid bootstrap();\n",
        app: { 'store.ts': 'export {};\n', 'commands.ts': 'export {};\n' },
        terminal: { 'TerminalView.ts': 'export class TerminalView {}\n', 'createTerminal.ts': 'export {};\n' },
        ui: { 'Titlebar.tsx': 'export const Titlebar = () => null;\n', 'StatusBar.tsx': 'export const StatusBar = () => null;\n' },
      },
    },
  },
};

export class FakeFs {
  readonly root: FsNode = build('', { home: { kekenik: SEED } });

  /** Normalise a (possibly Windows-style) path against cwd into an absolute POSIX path. */
  resolve(cwd: string, input: string): string {
    let p = input.replace(/\\/g, '/').replace(/^[A-Za-z]:/, '');
    if (p === '~' || p.startsWith('~/')) p = HOME + p.slice(1);
    if (!p.startsWith('/')) p = `${cwd}/${p}`;
    const out: string[] = [];
    for (const seg of p.split('/')) {
      if (!seg || seg === '.') continue;
      if (seg === '..') out.pop();
      else out.push(seg);
    }
    return '/' + out.join('/');
  }

  get(path: string): FsNode | null {
    let node: FsNode = this.root;
    for (const seg of path.split('/').filter(Boolean)) {
      if (node.type !== 'dir') return null;
      const next = node.children.get(seg);
      if (!next) return null;
      node = next;
    }
    return node;
  }

  list(path: string): FsNode[] | null {
    const n = this.get(path);
    if (!n || n.type !== 'dir') return null;
    return [...n.children.values()].sort((a, b) => a.name.localeCompare(b.name, 'en', { sensitivity: 'base' }));
  }

  private parentOf(path: string): { dir: FsNode & { type: 'dir' }; name: string } | null {
    const idx = path.lastIndexOf('/');
    const dir = this.get(path.slice(0, idx) || '/');
    const name = path.slice(idx + 1);
    return dir && dir.type === 'dir' && name ? { dir, name } : null;
  }

  mkdir(path: string): string | null {
    const p = this.parentOf(path);
    if (!p) return 'No such file or directory';
    if (p.dir.children.has(p.name)) return 'File exists';
    p.dir.children.set(p.name, { type: 'dir', name: p.name, children: new Map(), mtime: Date.now() });
    return null;
  }

  touch(path: string): string | null {
    const p = this.parentOf(path);
    if (!p) return 'No such file or directory';
    const existing = p.dir.children.get(p.name);
    if (existing) existing.mtime = Date.now();
    else p.dir.children.set(p.name, { type: 'file', name: p.name, content: '', mtime: Date.now(), exec: false });
    return null;
  }

  remove(path: string, recursive: boolean): string | null {
    const p = this.parentOf(path);
    const node = p?.dir.children.get(p.name);
    if (!p || !node) return 'No such file or directory';
    if (node.type === 'dir' && !recursive) return 'Is a directory';
    p.dir.children.delete(p.name);
    return null;
  }

  size(node: FsNode): number {
    return node.type === 'dir' ? 4096 : new TextEncoder().encode(node.content).length;
  }

  /** Display a path with `~` for home and the requested separator. */
  display(path: string, sep: '/' | '\\' = '/'): string {
    let p = path === HOME ? '~' : path.startsWith(HOME + '/') ? '~' + path.slice(HOME.length) : path;
    if (sep === '\\') p = p.replace(/\//g, '\\');
    return p;
  }
}

export const fakeFs = new FakeFs();
