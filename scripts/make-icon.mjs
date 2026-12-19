// Renders public/favicon.svg to the 1024 px master PNG used by `tauri icon` (npm run icons).
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { Resvg } from '@resvg/resvg-js';

const svg = readFileSync(new URL('../public/favicon.svg', import.meta.url));
const png = new Resvg(svg, { fitTo: { mode: 'width', value: 1024 }, background: 'rgba(0,0,0,0)' }).render().asPng();
mkdirSync(new URL('../src-tauri/icons/', import.meta.url), { recursive: true });
writeFileSync(new URL('../src-tauri/icons/icon-source.png', import.meta.url), png);
