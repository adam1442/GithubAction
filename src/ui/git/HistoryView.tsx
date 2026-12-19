import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import type { GitLogEntry } from '../../backend/types';
import { copyText } from '../../git/gitActions';
import { gitService, type GitSnap } from '../../git/gitService';
import { openDiff } from '../../git/gitUi';
import { Icon } from '../icons';
import { parseDiff, type DFile } from './diffModel';
import { avatarColor, initials, relTime, splitPath } from './gitFmt';
import { layoutGraph, type GraphRow } from './graph';

const ROW_H = 46;
const LANE_W = 14;
const MAX_LANES = 7;
const xOf = (c: number) => 10 + Math.min(c, MAX_LANES - 1) * LANE_W;

export function Avatar({ name, size = 16 }: { name: string; size?: number }) {
  return <span class="av" style={`--av:${avatarColor(name)};width:${size}px;height:${size}px;font-size:${Math.round(size * 0.46)}px`} aria-hidden="true">{initials(name)}</span>;
}

function curve(x1: number, y1: number, x2: number, y2: number): string {
  if (x1 === x2) return `M${x1} ${y1}V${y2}`;
  const m = (y1 + y2) / 2;
  return `M${x1} ${y1}C${x1} ${m} ${x2} ${m} ${x2} ${y2}`;
}

function Graph({ row, width, merge, head }: { row: GraphRow; width: number; merge: boolean; head: boolean }) {
  const mid = ROW_H / 2;
  const cx = xOf(row.col);
  const w = 10 + Math.min(width, MAX_LANES) * LANE_W;
  return (
    <svg class="gh-graph" width={w} height={ROW_H} viewBox={`0 0 ${w} ${ROW_H}`} aria-hidden="true">
      {row.passes.map((p) => <path class={`lane l${p.color}`} d={`M${xOf(p.col)} 0V${ROW_H}`} />)}
      {row.hasIn && <path class={`lane l${row.color}`} d={`M${cx} 0V${mid}`} />}
      {row.ins.map((p) => <path class={`lane l${p.color}`} d={curve(xOf(p.col), 0, cx, mid)} />)}
      {row.outs.map((o) => <path class={`lane l${o.color}`} d={curve(cx, mid, xOf(o.col), ROW_H)} />)}
      {head && <circle class={`node-halo l${row.color}`} cx={cx} cy={mid} r="7.5" />}
      <circle class={`node l${row.color}${merge ? ' is-merge' : ''}`} cx={cx} cy={mid} r={merge ? 4.2 : 4} />
    </svg>
  );
}

export function RefPill({ label }: { label: string }) {
  if (label.startsWith('HEAD -> ')) return <><span class="pill is-head">HEAD</span><span class="pill is-local">{label.slice(8)}</span></>;
  if (label === 'HEAD') return <span class="pill is-head">HEAD</span>;
  if (label.startsWith('tag: ')) return <span class="pill is-tag"><Icon name="gTag" size={10} />{label.slice(5)}</span>;
  if (label.includes('/') && /^(origin|upstream)\//.test(label)) return <span class="pill is-remote">{label}</span>;
  return <span class="pill is-local">{label}</span>;
}

function CommitDetail({ entry, cwd, onBack }: { entry: GitLogEntry; cwd: string; onBack(): void }) {
  const [files, setFiles] = useState<DFile[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setFiles(null);
    gitService.git.show(cwd, entry.hash).then((t) => { if (live) setFiles(parseDiff(t)); }, (e: unknown) => { if (live) setErr(e instanceof Error ? e.message : String(e)); });
    return () => { live = false; };
  }, [cwd, entry.hash]);
  const merge = entry.parents.length > 1;
  return (
    <div class="gcd">
      <button class="gcd-back" onClick={onBack}><Icon name="chevronLeft" size={14} />History</button>
      <h3 class="gcd-subject" dir="auto">{entry.subject}</h3>
      <div class="gcd-meta">
        <Avatar name={entry.author} size={22} />
        <div><b>{entry.author}</b>{entry.email && <span class="dim"> · {entry.email}</span>}<div class="dim">{new Date(entry.date).toLocaleString('en', { dateStyle: 'medium', timeStyle: 'short' })} · {relTime(entry.date)}</div></div>
      </div>
      <div class="gcd-refs">{entry.refs.map((r) => <RefPill key={r} label={r} />)}</div>
      <div class="gcd-hash">
        <button class="gcd-copy" onClick={() => { void copyText(entry.hash, 'commit hash'); }} data-tip="Copy full hash"><code>{entry.short}</code><Icon name="copy" size={11} /></button>
        {entry.parents.length > 0 && <span class="dim">{merge ? 'merges' : 'parent'} {entry.parents.map((p) => p.slice(0, 7)).join(' + ')}</span>}
      </div>
      <div class="gcd-files-h"><span>Changed files</span>{files && <i>{files.length}</i>}
        {files && files.length > 0 && <button class="gbtn is-small" onClick={() => openDiff({ cwd, path: '', staged: false, commit: entry.hash, title: entry.short })}>View full diff</button>}
      </div>
      {err && <p class="gp-more">{err}</p>}
      {!files && !err && <p class="gp-more">Loading…</p>}
      {files && !files.length && <p class="gp-more">{merge ? 'Merge commit — no changes of its own.' : 'No file changes.'}</p>}
      <div class="gs-list" role="list">
        {files?.map((f) => {
          const { name, dir } = splitPath(f.path);
          return (
            <div class="gf" role="listitem">
              <button class="gf-main" onClick={() => openDiff({ cwd, path: f.path, staged: false, commit: entry.hash, title: entry.short })} title={f.path}>
                <span class={`gf-badge k-${f.kind}`}>{f.kind === 'added' ? 'A' : f.kind === 'deleted' ? 'D' : f.kind === 'renamed' ? 'R' : 'M'}</span>
                <span class="gf-name">{name}</span><span class="gf-dir">{dir}</span>
                <span class="gf-stat"><i class="add">+{f.adds}</i> <i class="del">−{f.dels}</i></span>
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function HistoryView({ cwd, snap }: { cwd: string; snap: GitSnap }) {
  const [entries, setEntries] = useState<GitLogEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<GitLogEntry | null>(null);
  const [view, setView] = useState({ top: 0, h: 500 });
  const box = useRef<HTMLDivElement>(null);
  const raf = useRef(0);

  useEffect(() => {
    let live = true;
    gitService.git.log(cwd, 300, { all: true }).then(
      (l) => { if (live) { setEntries(l); setError(null); } },
      (e: unknown) => { if (live) setError(e instanceof Error ? e.message : String(e)); },
    );
    return () => { live = false; };
  }, [cwd, snap]);

  useEffect(() => {
    const el = box.current;
    if (!el) return undefined;
    const ro = new ResizeObserver(() => setView((v) => ({ ...v, h: el.clientHeight })));
    ro.observe(el);
    return () => ro.disconnect();
  }, [selected]);

  const layout = useMemo(() => (entries ? layoutGraph(entries) : null), [entries]);
  if (selected) return <CommitDetail entry={selected} cwd={cwd} onBack={() => setSelected(null)} />;
  if (error) return <p class="gp-more">{error}</p>;
  if (!entries || !layout) return <p class="gp-more">Loading history…</p>;
  const first = Math.max(0, Math.floor(view.top / ROW_H) - 6);
  const last = Math.min(entries.length, Math.ceil((view.top + view.h) / ROW_H) + 6);
  const headHash = entries.find((e) => e.refs.some((r) => r.startsWith('HEAD')))?.hash;
  const onScroll = (e: Event) => {
    const top = (e.currentTarget as HTMLElement).scrollTop;
    cancelAnimationFrame(raf.current);
    raf.current = requestAnimationFrame(() => setView((v) => ({ ...v, top })));
  };
  return (
    <div class="gh" ref={box} onScroll={onScroll} aria-label="Commit history">
      <div style={`height:${entries.length * ROW_H}px;position:relative`}>
        {entries.slice(first, last).map((e, k) => {
          const i = first + k;
          const shown = e.refs.slice(0, 3);
          return (
            <button key={e.hash} class="gh-row" style={`top:${i * ROW_H}px`} onClick={() => setSelected(e)} title={`${e.short} · ${e.subject}`}>
              <Graph row={layout.rows[i]} width={layout.width} merge={e.parents.length > 1} head={e.hash === headHash} />
              <span class="gh-main">
                <span class="gh-subject" dir="auto">{e.subject}</span>
                <span class="gh-meta">
                  {shown.map((r) => <RefPill key={r} label={r} />)}
                  {e.refs.length > 3 && <span class="pill is-more">+{e.refs.length - 3}</span>}
                  <Avatar name={e.author} size={14} />
                  <span class="gh-author">{e.author.split(' ')[0]}</span>
                  <span class="gh-date">{relTime(e.date)}</span>
                  <code class="gh-hash">{e.short}</code>
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
