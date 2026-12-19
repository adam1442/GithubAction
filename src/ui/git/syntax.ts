/** Tiny per-line syntax colouring for the diff viewer. Returns one class code per UTF-16 unit; no multi-line state. */
export type Lang = 'ts' | 'json' | 'py' | 'rs' | 'md' | 'css' | 'html' | 'ps1' | 'sh' | 'plain';
export const K = { plain: 0, kw: 1, str: 2, com: 3, num: 4, fn: 5, prop: 6 } as const;
export const KIND_CLASS = ['', 'tk-kw', 'tk-str', 'tk-com', 'tk-num', 'tk-fn', 'tk-prop'];

const EXT: Record<string, Lang> = {
  ts: 'ts', tsx: 'ts', js: 'ts', jsx: 'ts', mjs: 'ts', cjs: 'ts', json: 'json', py: 'py', rs: 'rs', md: 'md', css: 'css', html: 'html', htm: 'html',
  ps1: 'ps1', psm1: 'ps1', sh: 'sh', bash: 'sh',
};
export const langOf = (path: string): Lang => EXT[(path.split('.').pop() ?? '').toLowerCase()] ?? 'plain';

const words = (s: string) => new Set(s.split(' '));
const KW: Record<Lang, Set<string>> = {
  ts: words('const let var function return if else for while do switch case break continue new class extends implements interface type enum import from export default async await try catch finally throw typeof instanceof in of as void null undefined true false this super static readonly private public protected yield delete'),
  json: words('true false null'),
  py: words('def class return if elif else for while in not and or is import from as with try except finally raise pass lambda None True False self yield async await global nonlocal break continue del assert'),
  rs: words('fn let mut pub struct enum impl trait use mod crate self Self super match if else for while loop return break continue as in where move ref static const unsafe async await dyn type true false'),
  md: new Set(), css: words('important'), html: new Set(),
  ps1: words('function param if elseif else foreach for while do switch return throw try catch finally begin process end in $true $false $null'),
  sh: words('if then else elif fi for while do done case esac function return in export local echo exit'),
  plain: new Set(),
};
const LINE_COMMENT: Partial<Record<Lang, string>> = { ts: '//', rs: '//', py: '#', ps1: '#', sh: '#' };

export function highlight(text: string, lang: Lang): Uint8Array {
  const out = new Uint8Array(text.length);
  if (lang === 'plain' || text.length > 400) return out;
  const paint = (s: number, e: number, k: number) => out.fill(k, s, e);
  if (lang === 'md') {
    if (/^\s{0,3}#{1,6}\s/.test(text)) { paint(0, text.length, K.kw); return out; }
    for (const m of text.matchAll(/`[^`]*`/g)) paint(m.index, m.index + m[0].length, K.str);
    for (const m of text.matchAll(/^\s*(?:[-*+]|\d+\.)\s/g)) paint(m.index, m.index + m[0].length, K.num);
    for (const m of text.matchAll(/\[[^\]]*\]\([^)]*\)/g)) paint(m.index, m.index + m[0].length, K.fn);
    return out;
  }
  if ((lang === 'ts' || lang === 'rs' || lang === 'css') && /^\s*(\/\*|\*(?!\w))/.test(text)) { paint(0, text.length, K.com); return out; }
  const lc = LINE_COMMENT[lang];
  const re = /(\/\*.*?(?:\*\/|$))|(<!--.*?(?:-->|$))|("(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?|`(?:\\.|[^`\\])*`?)|(0x[0-9a-fA-F]+|\b\d[\d_]*(?:\.\d+)?(?:e[+-]?\d+)?\b|#[0-9a-fA-F]{3,8}\b)|(--?[A-Za-z][\w-]*|\$?[A-Za-z_][\w$]*|<\/?[A-Za-z][\w-]*)|(\/\/|#)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    const s = m.index;
    const e = s + m[0].length;
    if (m[1] || m[2]) paint(s, e, K.com);
    else if (m[3]) {
      const isKey = lang === 'json' && /^\s*:/.test(text.slice(e));
      paint(s, e, isKey ? K.prop : K.str);
    } else if (m[4]) paint(s, e, K.num);
    else if (m[5]) {
      const w = m[5];
      if (lang === 'html') { if (w.startsWith('<')) paint(s, e, K.kw); }
      else if (lang === 'css') { if (/^--|:\s*$/.test(w) || /^\s*:/.test(text.slice(e))) paint(s, e, K.prop); }
      else if (KW[lang].has(w)) paint(s, e, K.kw);
      else if (text[e] === '(' && !w.startsWith('-')) paint(s, e, K.fn);
      else if (lang === 'ps1' && /^-[A-Za-z]/.test(w)) paint(s, e, K.prop);
    } else if (m[6]) {
      if (lc && text.startsWith(lc, s) && (lc !== '#' || s === 0 || /\s/.test(text[s - 1]))) { paint(s, text.length, K.com); break; }
    }
  }
  return out;
}
