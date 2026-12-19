/** Unified-diff parser, word-level highlighter and row builders for the diff viewer (pure, no DOM). */
export interface DLine { t: 'ctx' | 'add' | 'del'; text: string; oldNo: number | null; newNo: number | null; words?: [number, number][] }
export interface DHunk { header: string; oldStart: number; oldCount: number; newStart: number; newCount: number; lines: DLine[] }
export interface DFile { path: string; oldPath: string; kind: 'modified' | 'added' | 'deleted' | 'renamed'; hunks: DHunk[]; adds: number; dels: number; binary: boolean }

const HUNK = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;

export function parseDiff(text: string): DFile[] {
  const files: DFile[] = [];
  let f: DFile | null = null;
  let h: DHunk | null = null;
  let o = 0;
  let n = 0;
  for (const raw of text.split('\n')) {
    if (raw.startsWith('diff --git ')) {
      const m = /^diff --git a\/(.+?) b\/(.+)$/.exec(raw);
      f = { path: m?.[2] ?? raw.slice(11), oldPath: m?.[1] ?? '', kind: 'modified', hunks: [], adds: 0, dels: 0, binary: false };
      files.push(f);
      h = null;
      continue;
    }
    if (!f) continue;
    if (!h) {
      if (raw.startsWith('new file mode')) f.kind = 'added';
      else if (raw.startsWith('deleted file mode')) f.kind = 'deleted';
      else if (raw.startsWith('rename from ')) { f.kind = 'renamed'; f.oldPath = raw.slice(12); }
      else if (raw.startsWith('Binary files') || raw.startsWith('GIT binary patch')) f.binary = true;
    }
    const m = HUNK.exec(raw);
    if (m) {
      h = { header: raw, oldStart: +m[1], oldCount: m[2] === undefined ? 1 : +m[2], newStart: +m[3], newCount: m[4] === undefined ? 1 : +m[4], lines: [] };
      f.hunks.push(h);
      o = h.oldStart;
      n = h.newStart;
      continue;
    }
    if (!h || raw === '' ) continue;
    const c = raw[0];
    const body = raw.slice(1);
    if (c === '+') { h.lines.push({ t: 'add', text: body, oldNo: null, newNo: n++ }); f.adds++; }
    else if (c === '-') { h.lines.push({ t: 'del', text: body, oldNo: o++, newNo: null }); f.dels++; }
    else if (c === ' ') h.lines.push({ t: 'ctx', text: body, oldNo: o++, newNo: n++ });
  }
  for (const file of files) for (const hunk of file.hunks) markWords(hunk);
  return files;
}

const TOKEN = /\s+|[A-Za-z0-9_\u00c0-\u024f\u0600-\u06ff]+|[\s\S]/gu;

/** Changed character ranges of `a` and `b` computed on word tokens (LCS). Null when the lines share too little. */
export function wordDiff(a: string, b: string): { a: [number, number][]; b: [number, number][] } | null {
  const A = a.match(TOKEN) ?? [];
  const B = b.match(TOKEN) ?? [];
  if (A.length > 300 || B.length > 300 || !A.length || !B.length) return null;
  const w = B.length + 1;
  const L = new Uint16Array((A.length + 1) * w);
  for (let i = A.length - 1; i >= 0; i--) for (let j = B.length - 1; j >= 0; j--) L[i * w + j] = A[i] === B[j] ? L[(i + 1) * w + j + 1] + 1 : Math.max(L[(i + 1) * w + j], L[i * w + j + 1]);
  if (L[0] * 2 < Math.min(A.length, B.length) * 0.6) return null;
  const ra: [number, number][] = [];
  const rb: [number, number][] = [];
  let i = 0;
  let j = 0;
  let pa = 0;
  let pb = 0;
  const push = (r: [number, number][], s: number, e: number) => { const last = r[r.length - 1]; if (last && last[1] === s) last[1] = e; else r.push([s, e]); };
  while (i < A.length || j < B.length) {
    if (i < A.length && j < B.length && A[i] === B[j]) { pa += A[i].length; pb += B[j].length; i++; j++; }
    else if (j >= B.length || (i < A.length && L[(i + 1) * w + j] >= L[i * w + j + 1])) { push(ra, pa, pa + A[i].length); pa += A[i].length; i++; }
    else { push(rb, pb, pb + B[j].length); pb += B[j].length; j++; }
  }
  return { a: ra.filter(([s, e]) => a.slice(s, e).trim()), b: rb.filter(([s, e]) => b.slice(s, e).trim()) };
}

function markWords(h: DHunk): void {
  const ls = h.lines;
  let i = 0;
  while (i < ls.length) {
    if (ls[i].t !== 'del') { i++; continue; }
    let d = i;
    while (d < ls.length && ls[d].t === 'del') d++;
    let a = d;
    while (a < ls.length && ls[a].t === 'add') a++;
    const n = Math.min(d - i, a - d);
    for (let k = 0; k < n; k++) {
      const r = wordDiff(ls[i + k].text, ls[d + k].text);
      if (r) { ls[i + k].words = r.a; ls[d + k].words = r.b; }
    }
    i = a;
  }
}

export type Row =
  | { k: 'file'; file: DFile }
  | { k: 'hunk'; fi: number; hi: number; no: number }
  | { k: 'line'; line: DLine }
  | { k: 'pair'; l: DLine | null; r: DLine | null }
  | { k: 'fold'; id: string; count: number }
  | { k: 'gap'; count: number };

const KEEP = 3;
const FOLD_MIN = 9;

export function buildRows(files: DFile[], split: boolean, expanded: ReadonlySet<string>, showFileHeaders: boolean): Row[] {
  const rows: Row[] = [];
  let hunkNo = 0;
  files.forEach((file, fi) => {
    if (showFileHeaders) rows.push({ k: 'file', file });
    file.hunks.forEach((h, hi) => {
      const prev = file.hunks[hi - 1];
      if (prev) { const gap = h.oldStart - (prev.oldStart + prev.oldCount); if (gap > 0) rows.push({ k: 'gap', count: gap }); }
      rows.push({ k: 'hunk', fi, hi, no: hunkNo++ });
      const ls = h.lines;
      let i = 0;
      const emit = (l: DLine) => rows.push(split ? { k: 'pair', l, r: l } : { k: 'line', line: l });
      while (i < ls.length) {
        if (ls[i].t === 'ctx') {
          let e = i;
          while (e < ls.length && ls[e].t === 'ctx') e++;
          const id = `${fi}:${hi}:${i}`;
          if (e - i >= FOLD_MIN && !expanded.has(id)) {
            const head = i === 0 ? 0 : KEEP;
            const tail = e === ls.length ? 0 : KEEP;
            for (let k = i; k < i + head; k++) emit(ls[k]);
            rows.push({ k: 'fold', id, count: e - i - head - tail });
            for (let k = e - tail; k < e; k++) emit(ls[k]);
          } else for (let k = i; k < e; k++) emit(ls[k]);
          i = e;
        } else if (!split) { emit(ls[i]); i++; }
        else {
          let d = i;
          const dels: DLine[] = [];
          const adds: DLine[] = [];
          while (d < ls.length && ls[d].t === 'del') dels.push(ls[d++]);
          while (d < ls.length && ls[d].t === 'add') adds.push(ls[d++]);
          const n = Math.max(dels.length, adds.length);
          for (let k = 0; k < n; k++) rows.push({ k: 'pair', l: dels[k] ?? null, r: adds[k] ?? null });
          i = d;
        }
      }
    });
  });
  return rows;
}

export function hunkText(h: DHunk): string {
  const pre = { ctx: ' ', add: '+', del: '-' } as const;
  return [h.header, ...h.lines.map((l) => pre[l.t] + l.text)].join('\n') + '\n';
}
