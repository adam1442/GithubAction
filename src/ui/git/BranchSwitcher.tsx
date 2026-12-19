import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import type { GitBranchInfo } from '../../backend/types';
import { getController } from '../../app/controller';
import { openMenu } from '../../app/ui';
import { activeCwd, checkoutRef, copyText } from '../../git/gitActions';
import { useActiveCwd, useGitSnap } from '../../git/hooks';
import { gitService } from '../../git/gitService';
import { gitUi } from '../../git/gitUi';
import { toast } from '../Toasts';
import { useStore } from '../hooks';
import { Icon } from '../icons';
import { fuzzy } from './gitFmt';

interface Item { kind: 'branch' | 'create'; b?: GitBranchInfo; idx: number[]; score: number }

function Hl({ text, idx }: { text: string; idx: number[] }) {
  if (!idx.length) return <>{text}</>;
  const set = new Set(idx);
  const out = [];
  let run = '';
  let on = false;
  for (let i = 0; i < text.length; i++) {
    const m = set.has(i);
    if (m !== on && run) { out.push(on ? <mark>{run}</mark> : run); run = ''; }
    on = m;
    run += text[i];
  }
  out.push(on ? <mark>{run}</mark> : run);
  return <>{out}</>;
}

const VALID = /^(?!.*\.\.)(?!\/)(?!.*\/$)[\w./-]+$/;

export function BranchSwitcher() {
  const anchor = useStore(gitUi, (s) => s.branchAnchor);
  const cwd = useActiveCwd();
  const snap = useGitSnap(cwd);
  const [branches, setBranches] = useState<GitBranchInfo[] | null>(null);
  const [query, setQuery] = useState('');
  const [sel, setSel] = useState(0);
  const [creating, setCreating] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const current = snap.status?.branch ?? null;

  const close = () => { gitUi.set({ branchAnchor: null }); getController().focusActive(); };

  useEffect(() => {
    input.current?.focus();
    const c = activeCwd();
    if (c) gitService.git.branches(c).then(setBranches, (e: unknown) => { toast(e instanceof Error ? e.message : String(e), 'danger'); close(); });
    const onDown = (e: PointerEvent) => { if (!(e.target as Element).closest('.bs, [data-bs-anchor]')) close(); };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  }, []);

  const items = useMemo<Item[]>(() => {
    if (!branches) return [];
    const out: Item[] = [];
    for (const b of branches) {
      if (b.name.endsWith('/HEAD')) continue;
      const m = fuzzy(query, b.name);
      if (m) out.push({ kind: 'branch', b, idx: m.idx, score: m.score + (b.current ? 0.5 : 0) });
    }
    if (query) out.sort((a, b) => b.score - a.score);
    return out;
  }, [branches, query]);

  useEffect(() => { setSel(0); }, [query, creating]);
  useEffect(() => { list.current?.querySelector('.is-sel')?.scrollIntoView({ block: 'nearest' }); }, [sel]);

  const locals = items.filter((i) => !i.b?.remote);
  const remotes = items.filter((i) => i.b?.remote);
  const ordered = query ? items : [...locals, ...remotes];
  const exists = !!branches?.some((b) => b.name === query);
  const canCreate = !!query && !exists && VALID.test(query);

  const pick = async (it: Item | undefined) => {
    const c = activeCwd();
    if (!c || !it?.b) return;
    close();
    if (it.b.current) return;
    await checkoutRef(c, it.b.name);
  };
  const create = async () => {
    const c = activeCwd();
    if (!c || !VALID.test(query)) { toast('Use letters, digits, “/”, “-”, “_” or “.” in a branch name', 'warn'); return; }
    close();
    await checkoutRef(c, query, true);
  };

  const onKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    const n = ordered.length;
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); setSel((sel + 1) % Math.max(1, n)); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); setSel((sel - 1 + Math.max(1, n)) % Math.max(1, n)); }
    else if (e.key === 'Enter') {
      e.preventDefault();
      if (creating) void create();
      else if (ordered[sel]) void pick(ordered[sel]);
      else if (canCreate) void create();
    }
  };

  const row = (it: Item, i: number) => {
    const b = it.b as GitBranchInfo;
    return (
      <button
        key={b.name} class={`bs-item${i === sel ? ' is-sel' : ''}${b.current ? ' is-current' : ''}`} role="option" aria-selected={i === sel}
        onMouseMove={() => { if (sel !== i) setSel(i); }} onClick={() => { void pick(it); }}
        onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY, items: [{ type: 'item', label: 'Copy branch name', icon: 'copy', onSelect: () => { void copyText(b.name, 'branch name'); } }] }); }}
      >
        <Icon name={b.remote ? 'gGlobe' : 'gitBranch'} size={14} />
        <span class="bs-name"><Hl text={b.name} idx={it.idx} /></span>
        {b.current && <span class="bs-cur"><Icon name="check" size={13} stroke={2} /></span>}
        {!!b.ahead && <span class="chip is-ahead">↑{b.ahead}</span>}
        {!!b.behind && <span class="chip is-behind">↓{b.behind}</span>}
        <span class="bs-sub">{b.subject}</span>
      </button>
    );
  };

  const pos = anchor && anchor.x >= 0 ? `left:${Math.min(anchor.x, window.innerWidth - 392)}px;${anchor.y > window.innerHeight / 2 ? `bottom:${window.innerHeight - anchor.y + 12}px` : `top:${anchor.y}px`}` : '';
  let idx = -1;
  return (
    <div class={`bs${anchor && anchor.x < 0 ? ' is-centered' : ''}`} style={pos} role="dialog" aria-label="Switch branch" onKeyDown={onKey}>
      <div class="bs-search">
        <Icon name={creating ? 'plus' : 'gSearch'} size={14} />
        <input
          ref={input} value={query} spellcheck={false} autocomplete="off" aria-label={creating ? 'New branch name' : 'Search branches'}
          placeholder={creating ? `New branch from ${current ?? 'HEAD'}…` : 'Search branches…'} onInput={(e) => setQuery((e.currentTarget as HTMLInputElement).value.trim())}
        />
        <kbd>{creating ? 'Enter · create' : 'Esc'}</kbd>
      </div>
      <div class="bs-list" ref={list} role="listbox">
        {!branches && <p class="bs-empty">Loading…</p>}
        {creating && <p class="bs-empty">Type a name and press Enter to create <b>{query || '…'}</b> from <b>{current ?? 'HEAD'}</b> and switch to it.</p>}
        {!creating && branches && !ordered.length && <p class="bs-empty">No branch matches “{query}”.</p>}
        {!creating && (query ? ordered.map((it) => row(it, ++idx)) : (
          <>
            {locals.length > 0 && <div class="bs-group">Local</div>}
            {locals.map((it) => row(it, ++idx))}
            {remotes.length > 0 && <div class="bs-group">Remote</div>}
            {remotes.map((it) => row(it, ++idx))}
          </>
        ))}
      </div>
      <div class="bs-foot">
        {creating
          ? <button class="bs-create" onClick={() => setCreating(false)}><Icon name="chevronLeft" size={13} />Back to branches</button>
          : <button class="bs-create" onClick={() => { setCreating(true); input.current?.focus(); }}><Icon name="plus" size={13} />Create branch from here…</button>}
        {!creating && canCreate && <button class="bs-create is-hot" onClick={() => { void create(); }}>Create “{query}”</button>}
      </div>
    </div>
  );
}
