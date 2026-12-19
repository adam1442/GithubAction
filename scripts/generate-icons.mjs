import { readFileSync } from 'node:fs';
import { mkdirSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { Resvg } from '@resvg/resvg-js';

mkdirSync('src-tauri/icons', { recursive: true });
const svg = readFileSync('src-tauri/icon.svg');
const png = new Resvg(svg, { fitTo: { mode: 'width', value: 1024 } }).render().asPng();
writeFileSync('src-tauri/icons/icon.png', png);
execFileSync('npx', ['@tauri-apps/cli', 'icon', 'src-tauri/icons/icon.png', '--output', 'src-tauri/icons'], { stdio: 'inherit' });
