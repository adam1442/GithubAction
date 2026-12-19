import { useEffect, useRef, useState } from 'preact/hooks';
import { getController } from '../../app/controller';
import type { GitStatus } from '../../backend/types';
import { typeInTerminal } from '../../git/gitActions';
import { gitService } from '../../git/gitService';
import { useActiveCwd, useGitSnap } from '../../git/hooks';
import { gitUi, MAX_PANEL, MIN_PANEL, saveGitUi } from '../../git/gitUi';
import { useStore } from '../hooks';
import { Icon } from '../icons';
import { ChangesView } from './ChangesView';
import { repoName } from './gitFmt';
import { HistoryView } from './HistoryView';

const clamp = (w: number) => Math.min(MAX_PANEL, Math.max(MIN_PANEL, w));

function Resizer() {
  const width = useStore(gitUi, (s) => s.width);
  const onDown = (e: PointerEvent) => {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const w0 = gitUi.get().width;
    let raf = 0;
    const move = (ev: PointerEvent) => { cancelAnimationFrame(raf); raf = requestAnimationFrame(() => gitUi.set({ width: clamp(w0 + (x0 - ev.clientX)) })); };
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); saveGitUi(); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };
  return (
    <div
      class="gp-resize" role="separator" aria-orientation="vertical" aria-label="Resize Source Control panel" aria-valuenow={width} aria-valuemin={MIN_PANEL} aria-valuemax={MAX_PANEL}
      tabIndex={0} onPointerDown={onDown}
      onKeyDown={(e) => { const d = e.key === 'ArrowLeft' ? 16 : e.key === 'ArrowRight' ? -16 : 0; if (d) { e.preventDefault(); gitUi.set({ width: clamp(width + d) }); saveGitUi(); } }}
    />
  );
}

function Header({ cwd, status }: { cwd: string; status: GitStatus }) {
  const [busy, setBusy] = useState(false);
  const refresh = async () => { setBusy(true); await gitService.refresh(cwd, 'manual', true); setBusy(false); };
  const branch = status.branch ?? `detached @ ${status.head ?? ''}`;
  return (
    <header class="gp-head">
      <div class="gp-title">
        <span class="gp-repo"><Icon name="gitBranch" size={15} />{repoName(status.root)}</span>
        <span class="gp-actions">
          <button class="gp-ico" aria-label="Refresh" data-tip="Refresh" onClick={() => { void refresh(); }}><Icon name="gRefresh" size={14} class={busy ? 'is-spin' : ''} /></button>
          <button class="gp-ico" aria-label="Fetch" data-tip="Fetch — types in the terminal" onClick={() => typeInTerminal('git fetch --all --prune')}><Icon name="gFetch" size={14} /></button>
          <button class="gp-ico" aria-label="Pull" data-tip="Pull — types in the terminal" onClick={() => typeInTerminal('git pull')}><Icon name="gPull" size={14} /></button>
          <button class="gp-ico" aria-label="Push" data-tip="Push — types in the terminal" onClick={() => typeInTerminal('git push')}><Icon name="gPush" size={14} /></button>
          <span class="gp-sep" />
          <button class="gp-ico" aria-label="Close panel" data-tip="Close · Ctrl+Shift+G" onClick={() => gitUi.set({ open: false })}><Icon name="x" size={15} /></button>
        </span>
      </div>
      <div class="gp-chips">
        <button class="chip is-branch" data-bs-anchor data-tip="Switch branch" onClick={(e) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); gitUi.set({ branchAnchor: gitUi.get().branchAnchor ? null : { x: r.left, y: r.bottom + 6 } }); }}>
          <Icon name="gitBranch" size={12} />{branch}<Icon name="chevronDown" size={11} />
        </button>
        {status.ahead > 0 && <span class="chip is-ahead" data-tip={`${status.ahead} commit${status.ahead > 1 ? 's' : ''} to push`}>↑{status.ahead}</span>}
        {status.behind > 0 && <span class="chip is-behind" data-tip={`${status.behind} commit${status.behind > 1 ? 's' : ''} to pull`}>↓{status.behind}</span>}
        {status.stashCount > 0 && <span class="chip" data-tip={`${status.stashCount} stash entr${status.stashCount > 1 ? 'ies' : 'y'}`}><Icon name="gStash" size={12} />{status.stashCount}</span>}
        {status.operation && <span class="chip is-op">{status.operation}</span>}
      </div>
    </header>
  );
}

function NoRepo({ cwd, loaded }: { cwd: string | null; loaded: boolean }) {
  return (
    <div class="gp-empty">
      <svg viewBox="0 0 160 120" width="160" height="120" aria-hidden="true">
        <defs><linearGradient id="gpe" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="var(--accent)" /><stop offset=".55" stop-color="var(--accent-2)" /><stop offset="1" stop-color="var(--accent-3)" /></linearGradient></defs>
        <rect x="22" y="20" width="116" height="80" rx="14" fill="color-mix(in srgb, var(--accent) 8%, transparent)" stroke="var(--border-strong)" />
        <path d="M60 36v34M60 70c0-12 12-12 24-12h14" fill="none" stroke="url(#gpe)" stroke-width="3" stroke-linecap="round" />
        <circle cx="60" cy="34" r="7" fill="var(--bg-1)" stroke="url(#gpe)" stroke-width="3" />
        <circle cx="60" cy="76" r="7" fill="var(--bg-1)" stroke="url(#gpe)" stroke-width="3" />
        <circle cx="104" cy="58" r="7" fill="var(--bg-1)" stroke="url(#gpe)" stroke-width="3" />
        <path d="M118 96l10 10M128 96l-10 10" stroke="var(--text-3)" stroke-width="2.5" stroke-linecap="round" />
      </svg>
      <b>{cwd && loaded ? 'Not a Git repository' : 'No repository here'}</b>
      <span>Open a terminal in a git repository to see its changes, history and branches.</span>
      {cwd && loaded && <button class="gbtn is-primary" onClick={() => typeInTerminal('git init')}><Icon name="gitBranch" size={14} />Initialize repository</button>}
    </div>
  );
}

export function GitPanel() {
  const cwd = useActiveCwd();
  const snap = useGitSnap(cwd);
  const tab = useStore(gitUi, (s) => s.tab);
  const status = snap.status;
  const root = useRef<HTMLDivElement>(null);
  // keyboard users land in the panel when it opens (xterm would swallow Tab); Esc hands focus back to the terminal
  useEffect(() => { const r = requestAnimationFrame(() => root.current?.querySelector<HTMLElement>('.gp-tabs .is-on, .gp-ico')?.focus()); return () => cancelAnimationFrame(r); }, []);
  const count = status ? status.staged.length + status.unstaged.length + status.untracked.length + status.conflicted.length : 0;
  return (
    <div class="gp" ref={root} role="complementary" aria-label="Source Control" onKeyDown={(e) => { if (e.key === 'Escape' && !gitUi.get().diff && !gitUi.get().branchAnchor) { e.preventDefault(); getController().focusActive(); } }}>
      <Resizer />
      {!status || !cwd ? (
        <>
          <header class="gp-head"><div class="gp-title"><span class="gp-repo"><Icon name="gitBranch" size={15} />Source Control</span>
            <span class="gp-actions"><button class="gp-ico" aria-label="Close panel" data-tip="Close · Ctrl+Shift+G" onClick={() => gitUi.set({ open: false })}><Icon name="x" size={15} /></button></span></div></header>
          <NoRepo cwd={cwd} loaded={snap.loaded} />
        </>
      ) : (
        <>
          <Header cwd={cwd} status={status} />
          <div class="gp-tabs" role="tablist">
            <button role="tab" aria-selected={tab === 'changes'} class={tab === 'changes' ? 'is-on' : ''} onClick={() => gitUi.set({ tab: 'changes' })}>Changes{count > 0 && <i>{count}</i>}</button>
            <button role="tab" aria-selected={tab === 'history'} class={tab === 'history' ? 'is-on' : ''} onClick={() => gitUi.set({ tab: 'history' })}>History</button>
          </div>
          {tab === 'changes' ? <ChangesView cwd={cwd} status={status} /> : <HistoryView cwd={cwd} snap={snap} />}
        </>
      )}
    </div>
  );
}
