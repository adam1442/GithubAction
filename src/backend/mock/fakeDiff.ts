/** Minimal but real unified-diff generator (LCS on the changed middle) used by the fake git repository. */
interface Op { t: ' ' | '-' | '+'; s: string }

const lines = (t: string): string[] => (t === '' ? [] : t.replace(/\n$/, '').split('\n'));

function diffOps(a: string[], b: string[]): Op[] {
  let p = 0;
  while (p < a.length && p < b.length && a[p] === b[p]) p++;
  let q = 0;
  while (q < a.length - p && q < b.length - p && a[a.length - 1 - q] === b[b.length - 1 - q]) q++;
  const A = a.slice(p, a.length - q);
  const B = b.slice(p, b.length - q);
  const ops: Op[] = a.slice(0, p).map((s) => ({ t: ' ', s }));
  const n = A.length;
  const m = B.length;
  if (n * m > 4_000_000) {
    for (const s of A) ops.push({ t: '-', s });
    for (const s of B) ops.push({ t: '+', s });
  } else {
    const w = m + 1;
    const L = new Uint16Array((n + 1) * w);
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) L[i * w + j] = A[i] === B[j] ? L[(i + 1) * w + j + 1] + 1 : Math.max(L[(i + 1) * w + j], L[i * w + j + 1]);
    }
    let i = 0;
    let j = 0;
    while (i < n && j < m) {
      if (A[i] === B[j]) { ops.push({ t: ' ', s: A[i] }); i++; j++; }
      else if (L[(i + 1) * w + j] >= L[i * w + j + 1]) ops.push({ t: '-', s: A[i++] });
      else ops.push({ t: '+', s: B[j++] });
    }
    while (i < n) ops.push({ t: '-', s: A[i++] });
    while (j < m) ops.push({ t: '+', s: B[j++] });
  }
  for (const s of a.slice(a.length - q)) ops.push({ t: ' ', s });
  return ops;
}

export function shortHash(text: string): string {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < text.length; i++) { h ^= text.charCodeAt(i); h = Math.imul(h, 16777619) >>> 0; }
  return h.toString(16).padStart(8, '0').slice(0, 7);
}

/** `a`/`b` = file contents (null = file does not exist). Returns '' when identical. */
export function unifiedDiff(path: string, a: string | null, b: string | null, ctx = 3): string {
  if (a === b) return '';
  const out = [`diff --git a/${path} b/${path}`];
  if (a === null) out.push('new file mode 100644', `index 0000000..${shortHash(b ?? '')}`, '--- /dev/null', `+++ b/${path}`);
  else if (b === null) out.push('deleted file mode 100644', `index ${shortHash(a)}..0000000`, `--- a/${path}`, '+++ /dev/null');
  else out.push(`index ${shortHash(a)}..${shortHash(b)} 100644`, `--- a/${path}`, `+++ b/${path}`);
  const al = lines(a ?? '');
  const ops = diffOps(al, lines(b ?? ''));
  const aNo: number[] = [];
  const bNo: number[] = [];
  let x = 1;
  let y = 1;
  const changes: number[] = [];
  ops.forEach((o, i) => {
    aNo.push(x);
    bNo.push(y);
    if (o.t !== '+') x++;
    if (o.t !== '-') y++;
    if (o.t !== ' ') changes.push(i);
  });
  let k = 0;
  while (k < changes.length) {
    let last = k;
    while (last + 1 < changes.length && changes[last + 1] - changes[last] <= ctx * 2) last++;
    const start = Math.max(0, changes[k] - ctx);
    const end = Math.min(ops.length, changes[last] + ctx + 1);
    const slice = ops.slice(start, end);
    const aCount = slice.filter((o) => o.t !== '+').length;
    const bCount = slice.filter((o) => o.t !== '-').length;
    const aStart = aCount ? aNo[start] : aNo[start] - 1;
    const bStart = bCount ? bNo[start] : bNo[start] - 1;
    let head = '';
    if (!path.endsWith('.md')) {
      for (let r = aNo[start] - 2; r >= 0; r--) {
        if (/^[A-Za-z_$]/.test(al[r] ?? '')) { head = ' ' + al[r].slice(0, 60); break; }
      }
    }
    const range = (s: number, c: number) => (c === 1 ? `${s}` : `${s},${c}`);
    out.push(`@@ -${range(aStart, aCount)} +${range(bStart, bCount)} @@${head}`);
    for (const o of slice) out.push(o.t + o.s);
    k = last + 1;
  }
  return out.join('\n') + '\n';
}
