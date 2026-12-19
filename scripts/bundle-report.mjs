// Prints gzip sizes of every file in dist/ (run after `npm run build:split`). Usage: node scripts/bundle-report.mjs [--md]
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const root = 'dist';
const rows = [];
const walk = (dir) => {
  for (const f of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, f.name);
    if (f.isDirectory()) { walk(p); continue; }
    const buf = fs.readFileSync(p);
    const gz = /\.(js|css|html|svg)$/.test(f.name) ? zlib.gzipSync(buf, { level: 9 }).length : buf.length;
    rows.push({ file: path.relative(root, p), raw: buf.length, gz });
  }
};
walk(root);
rows.sort((a, b) => b.gz - a.gz);
const kb = (n) => (n / 1024).toFixed(1);
const sum = (re) => rows.filter((r) => re.test(r.file)).reduce((a, r) => a + r.gz, 0);
const md = process.argv.includes('--md');
if (md) console.log('| file | raw KB | gzip KB |\n|---|---:|---:|');
for (const r of rows) console.log(md ? `| ${r.file} | ${kb(r.raw)} | ${kb(r.gz)} |` : `${r.file.padEnd(44)} ${kb(r.raw).padStart(8)} KB raw ${kb(r.gz).padStart(8)} KB gzip`);
const xterm = rows.filter((r) => /xterm/.test(r.file) && r.file.endsWith('.js')).reduce((a, r) => a + r.gz, 0);
const js = sum(/\.js$/);
console.log(`\nJS total gzip ${kb(js)} KB · xterm chunk ${kb(xterm)} KB · JS excl. xterm ${kb(js - xterm)} KB · CSS ${kb(sum(/\.css$/))} KB`);
