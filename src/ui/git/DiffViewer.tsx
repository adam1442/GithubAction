import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import { getController } from '../../app/controller';
import { appStore } from '../../app/store';
import { backendClipboard } from '../../git/clip';
import { gitService } from '../../git/gitService';
import { closeDiff, gitUi, type DiffTarget } from '../../git/gitUi';
import { toast } from '../Toasts';
import { useStore } from '../hooks';
import { Icon } from '../icons';
import { buildRows, hunkText, parseDiff, type DFile, type DLine, type Row } from './diffModel';
import { splitPath } from './gitFmt';
import { highlight, KIND_CLASS, langOf, type Lang } from './syntax';

const ROW_H = 20;
const VIRTUAL_FROM = 1500;
const OVERSCAN = 40;

function Code({ text, lang, words }: { text: string; lang: Lang; words?: [number, number][] }) {
  if (!text) return <span>{'\u200b'}</span>;
  const kinds = highlight(text, lang);
  let mask: Uint8Array | null = null;
  if (words?.length) {
    mask = new Uint8Array(text.length);
    for (const [s, e] of words) mask.fill(1, s, e);
  }
  const out = [];
  let start = 0;
  for (let i = 1; i <= text.length; i++) {
    if (i === text.length || kinds[i] !== kinds[start] || (mask && mask[i] !== mask[start])) {
      const cls = `${KIND_CLASS[kinds[start]]}${mask && mask[start] ? ' dw' : ''}`;
      out.push(cls ? <span class={cls}>{text.slice(start, i)}</span> : text.slice(start, i));
      start = i;
    }
  }
  return <>{out}</>;
}

const SIGN = { ctx: ' ', add: '+', del: '−' } as const;

function UnifiedLine({ line, lang }: { line: DLine; lang: Lang }) {
  return (
    <div class={`gd-row gd-line is-${line.t}`}>
      <span class="gd-no">{line.oldNo ?? ''}</span>
      <span class="gd-no">{line.newNo ?? ''}</span>
      <span class="gd-sign">{SIGN[line.t]}</span>
      <span class="gd-text"><Code text={line.text} lang={lang} words={line.words} /></span>
    </div>
  );
}

function Half({ line, side, lang }: { line: DLine | null; side: 'l' | 'r'; lang: Lang }) {
  if (!line) return <div class="gd-half is-empty" />;
  return (
    <div class={`gd-half is-${line.t}`}>
      <span class="gd-no">{(side === 'l' ? line.oldNo : line.newNo) ?? ''}</span>
      <span class="gd-text"><Code text={line.text} lang={lang} words={line.words} /></span>
    </div>
  );
}

async function loadDiff(t: DiffTarget, full: boolean): Promise<DFile[]> {
  const g = gitService.git;
  const text = t.commit ? await g.show(t.cwd, t.commit) : await g.diff(t.cwd, t.path, t.staged, full ? { context: 100000 } : undefined);
  const files = parseDiff(text);
  return t.commit && t.path ? files.filter((f) => f.path === t.path) : files;
}

function DiffDialog({ target }: { target: DiffTarget }) {
  const defaultMode = useStore(appStore, (s) => s.settings.gitDiffMode);
  const [split, setSplit] = useState(defaultMode === 'split');
  const [full, setFull] = useState(false);
  const [files, setFiles] = useState<DFile[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const [active, setActive] = useState(0);
  const [view, setView] = useState({ top: 0, h: 600 });
  const root = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const seq = useRef(0);

  useEffect(() => {
    const id = ++seq.current;
    loadDiff(target, full).then(
      (f) => { if (id === seq.current) { setFiles(f); setError(null); setActive(0); } },
      (e: unknown) => { if (id === seq.current) setError(e instanceof Error ? e.message : String(e)); },
    );
  }, [target, full]);

  useEffect(() => {
    const el = root.current;
    el?.focus();
    const ro = new ResizeObserver(() => { if (body.current) setView((v) => ({ ...v, h: body.current?.clientHeight ?? v.h })); });
    if (body.current) ro.observe(body.current);
    return () => { ro.disconnect(); getController().focusActive(); };
  }, []);

  const multi = !!target.commit && (files?.length ?? 0) > 1;
  const rows: Row[] = useMemo(() => (files ? buildRows(files, split, expanded, multi) : []), [files, split, expanded, multi]);
  const hunkRows = useMemo(() => rows.flatMap((r, i) => (r.k === 'hunk' ? [i] : [])), [rows]);
  const virtual = rows.length > VIRTUAL_FROM;
  const first = virtual ? Math.max(0, Math.floor(view.top / ROW_H) - OVERSCAN) : 0;
  const last = virtual ? Math.min(rows.length, Math.ceil((view.top + view.h) / ROW_H) + OVERSCAN) : rows.length;
  const adds = files?.reduce((n, f) => n + f.adds, 0) ?? 0;
  const dels = files?.reduce((n, f) => n + f.dels, 0) ?? 0;
  const single = files?.length === 1 ? files[0] : null;
  const shownPath = single?.path ?? target.path;
  const parts = splitPath(shownPath);

  const jump = (n: number) => {
    if (!hunkRows.length) return;
    const k = Math.max(0, Math.min(hunkRows.length - 1, n));
    setActive(k);
    body.current?.scrollTo({ top: Math.max(0, hunkRows[k] * ROW_H - ROW_H) });
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeDiff(); }
    else if (e.key === 'j') { e.preventDefault(); jump(active + 1); }
    else if (e.key === 'k') { e.preventDefault(); jump(active - 1); }
    else if (e.key === 'm') { e.preventDefault(); setSplit((v) => !v); }
    else if (e.key === 'f' && !target.commit) { e.preventDefault(); setFull((v) => !v); }
  };

  const lang = langOf(shownPath);
  const renderRow = (r: Row, i: number) => {
    switch (r.k) {
      case 'file': return <div key={i} class="gd-row gd-file"><Icon name="gDiff" size={13} /><b>{splitPath(r.file.path).name}</b><span class="dim">{splitPath(r.file.path).dir}</span><span class="gd-stat"><i class="add">+{r.file.adds}</i> <i class="del">−{r.file.dels}</i></span></div>;
      case 'hunk': {
        const f = (files as DFile[])[r.fi];
        const h = f.hunks[r.hi];
        const at = h.header.indexOf('@@', 2);
        return (
          <div key={i} class={`gd-row gd-hunk${r.no === active ? ' is-active' : ''}`}>
            <span class="gd-hunk-range">{h.header.slice(0, at + 2)}</span><span class="gd-hunk-ctx">{h.header.slice(at + 2)}</span>
            <button class="gd-mini" tabIndex={-1} onClick={() => { void backendClipboard(hunkText(h)); toast('Hunk copied', 'info', { duration: 1000 }); }}><Icon name="copy" size={11} />Copy hunk</button>
          </div>
        );
      }
      case 'line': return <UnifiedLine key={i} line={r.line} lang={lang} />;
      case 'pair': return <div key={i} class="gd-row gd-pair"><Half line={r.l} side="l" lang={lang} /><Half line={r.r} side="r" lang={lang} /></div>;
      case 'fold': return <button key={i} class="gd-row gd-fold" tabIndex={-1} onClick={() => setExpanded(new Set([...expanded, r.id]))}>⋯ {r.count} unchanged lines</button>;
      case 'gap': return target.commit
        ? <div key={i} class="gd-row gd-fold is-static">⋯ {r.count} unchanged lines</div>
        : <button key={i} class="gd-row gd-fold" tabIndex={-1} onClick={() => setFull(true)}>⋯ {r.count} unchanged lines · show full file</button>;
    }
  };

  return (
    <div class="gd-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) closeDiff(); }}>
      <div class="gd" ref={root} role="dialog" aria-modal="true" aria-label={`Diff of ${shownPath || 'changes'}`} tabIndex={-1} onKeyDown={onKey}>
        <header class="gd-head">
          <div class="gd-title">
            <Icon name="gDiff" size={15} />
            <span class="gd-path"><span class="dim">{parts.dir}</span><b>{parts.name || target.title}</b></span>
            {target.title && single && <span class="gd-tag">{target.title}</span>}
            {!target.commit && <span class="gd-tag">{target.untracked ? 'New file' : target.staged ? 'Staged' : 'Working tree'}</span>}
            {files && <span class="gd-stat"><i class="add">+{adds}</i> <i class="del">−{dels}</i></span>}
          </div>
          <div class="gd-tools">
            <div class="seg" role="group" aria-label="Diff layout">
              <button aria-pressed={!split} class={!split ? 'is-on' : ''} onClick={() => setSplit(false)}>Unified</button>
              <button aria-pressed={split} class={split ? 'is-on' : ''} onClick={() => setSplit(true)}>Side by side</button>
            </div>
            {!target.commit && <button class={`gd-btn${full ? ' is-on' : ''}`} aria-pressed={full} data-tip="Show the whole file · F" onClick={() => setFull((v) => !v)}>Full file</button>}
            <div class="gd-nav">
              <button class="gd-icon" aria-label="Previous hunk" data-tip="Previous hunk · K" disabled={!hunkRows.length} onClick={() => jump(active - 1)}><Icon name="gUp" size={14} /></button>
              <span class="gd-count">{hunkRows.length ? `${Math.min(active + 1, hunkRows.length)} / ${hunkRows.length}` : '–'}</span>
              <button class="gd-icon" aria-label="Next hunk" data-tip="Next hunk · J" disabled={!hunkRows.length} onClick={() => jump(active + 1)}><Icon name="chevronDown" size={14} /></button>
            </div>
            <button class="gd-icon" aria-label="Copy path" data-tip="Copy path" onClick={() => { void backendClipboard(shownPath); toast('Path copied', 'info', { duration: 1000 }); }}><Icon name="copy" size={14} /></button>
            <button class="gd-icon" aria-label="Close diff" data-tip="Close · Esc" onClick={closeDiff}><Icon name="x" size={15} /></button>
          </div>
        </header>
        <div class="gd-body" ref={body} onScroll={(e) => { const top = (e.currentTarget as HTMLElement).scrollTop; if (virtual) setView((v) => ({ ...v, top })); }}>
          {error && <div class="gd-empty"><Icon name="alertCircle" size={22} /><p>{error}</p></div>}
          {!error && !files && <div class="gd-empty"><p>Loading diff…</p></div>}
          {files && !rows.length && !error && <div class="gd-empty"><Icon name="checkCircle" size={22} /><p>{files.some((f) => f.binary) ? 'Binary file — no preview.' : 'No differences.'}</p></div>}
          {virtual && <div style={`height:${first * ROW_H}px`} />}
          {rows.slice(first, last).map((r, i) => renderRow(r, first + i))}
          {virtual && <div style={`height:${(rows.length - last) * ROW_H}px`} />}
        </div>
        <footer class="gd-foot"><kbd>J</kbd><kbd>K</kbd> hunks <kbd>M</kbd> layout {!target.commit && <><kbd>F</kbd> full file </>}<kbd>Esc</kbd> close{virtual && <span class="gd-virt">{rows.length.toLocaleString()} rows · virtualised</span>}</footer>
      </div>
    </div>
  );
}

export function DiffViewer() {
  const target = useStore(gitUi, (s) => s.diff);
  return target ? <DiffDialog target={target} /> : null;
}
