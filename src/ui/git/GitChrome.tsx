import { useEffect, useState } from 'preact/hooks';
import { appStore } from '../../app/store';
import { openMenu } from '../../app/ui';
import { copyText } from '../../git/gitActions';
import { useActiveCwd, useGitSnap, useTabShell } from '../../git/hooks';
import { gitUi } from '../../git/gitUi';
import { leaves } from '../../layout/paneTree';
import type { Tab } from '../../layout/workspace';
import { useStore } from '../hooks';
import { Icon } from '../icons';
import { lazyComponent } from '../lazy';

const GitPanel = lazyComponent(() => import('./GitPanel').then((m) => m.GitPanel));
const BranchSwitcher = lazyComponent(() => import('./BranchSwitcher').then((m) => m.BranchSwitcher));
const DiffViewer = lazyComponent(() => import('./DiffViewer').then((m) => m.DiffViewer));

/** Slide-in Source Control dock. Width changes instantly (one terminal refit); only the panel itself animates. */
export function GitDock() {
  const wanted = useStore(gitUi, (s) => s.open);
  const enabled = useStore(appStore, (s) => s.settings.gitEnabled);
  const width = useStore(gitUi, (s) => s.width);
  const open = wanted && enabled;
  const [mounted, setMounted] = useState(open);
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (open) {
      setMounted(true);
      const r = requestAnimationFrame(() => requestAnimationFrame(() => setShown(true)));
      return () => cancelAnimationFrame(r);
    }
    setShown(false);
    const t = window.setTimeout(() => setMounted(false), 200); // one-shot: lets the exit transition finish
    return () => window.clearTimeout(t);
  }, [open]);
  if (!mounted) return null;
  return <aside class={`gdock${shown ? ' is-open' : ''}`} style={`--gp-w:${width}px`}><GitPanel /></aside>;
}

export function GitOverlays() {
  const diff = useStore(gitUi, (s) => !!s.diff);
  const branch = useStore(gitUi, (s) => !!s.branchAnchor);
  return <>{branch && <BranchSwitcher />}{diff && <DiffViewer />}</>;
}

/** Status-bar segment:  main ↑2 ↓1  ●3 ✚2 ?1 */
export function GitSegment() {
  const on = useStore(appStore, (s) => s.settings.gitEnabled && s.settings.gitShowInStatusBar);
  const arrows = useStore(appStore, (s) => s.settings.gitShowAheadBehind);
  const panelOpen = useStore(gitUi, (s) => s.open);
  const cwd = useActiveCwd();
  const snap = useGitSnap(on ? cwd : null);
  const s = snap.status;
  if (!on || !s) return null;
  const branch = s.branch ?? `@ ${s.head ?? 'HEAD'}`;
  const open = (e: MouseEvent) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); gitUi.set({ branchAnchor: gitUi.get().branchAnchor ? null : { x: r.left, y: r.top } }); };
  const plural = (n: number, w: string) => `${n} ${w}`;
  return (
    <div class="sb-gitseg">
      <button
        class="sb-item sb-git" data-bs-anchor aria-label={`Branch ${branch}. Click to switch branch`} data-tip="Switch branch · Ctrl+Alt+B" onClick={open}
        onContextMenu={(e) => { e.preventDefault(); if (s.branch) openMenu({ x: e.clientX, y: e.clientY - 40, items: [{ type: 'item', label: 'Copy branch name', icon: 'copy', onSelect: () => { void copyText(s.branch as string, 'branch name'); } }] }); }}
      >
        <Icon name="gitBranch" size={13} />
        <span class="sb-branch">{branch}</span>
        {arrows && s.ahead > 0 && <span class="gc is-ahead" data-tip={`${s.ahead} to push`}>↑{s.ahead}</span>}
        {arrows && s.behind > 0 && <span class="gc is-behind" data-tip={`${s.behind} to pull`}>↓{s.behind}</span>}
        {s.conflicted.length > 0 && <span class="gc is-conflict" data-tip={plural(s.conflicted.length, 'conflicted')}>✖{s.conflicted.length}</span>}
        {s.unstaged.length > 0 && <span class="gc is-mod" data-tip={plural(s.unstaged.length, 'modified')}>●{s.unstaged.length}</span>}
        {s.staged.length > 0 && <span class="gc is-staged" data-tip={plural(s.staged.length, 'staged')}>✚{s.staged.length}</span>}
        {s.untracked.length > 0 && <span class="gc is-new" data-tip={plural(s.untracked.length, 'untracked')}>?{s.untracked.length}</span>}
      </button>
      <button class={`sb-item sb-gitpanel${panelOpen ? ' is-on' : ''}`} aria-label="Toggle Source Control panel" aria-pressed={panelOpen} data-tip="Source Control · Ctrl+Shift+G" onClick={() => gitUi.set({ open: !panelOpen })}>
        <Icon name="gPanel" size={13} />
      </button>
    </div>
  );
}

/** Tab extras: running-command spinner (exists only while 133;C…133;D is active) and the branch chip. */
export function TabGit({ tab }: { tab: Tab }) {
  const show = useStore(appStore, (s) => s.settings.gitEnabled && s.settings.gitShowInTabs);
  const { cwd, running } = useTabShell(tab, leaves(tab.root).map((l) => l.id));
  const done = useStore(appStore, (s) => s.flags[tab.id]?.done);
  const snap = useGitSnap(show ? cwd : null);
  const st = snap.status;
  const tone = !st ? '' : st.conflicted.length ? 'conflict' : st.staged.length + st.unstaged.length + st.untracked.length ? 'dirty' : 'clean';
  return (
    <>
      {running && <span class="tab-spin" role="status" aria-label="Command running" />}
      {!running && done && (
        <span class={`tab-done ${done.ok ? 'is-ok' : 'is-fail'}`} role="status" aria-label={done.ok ? 'Command finished' : 'Command failed'} data-tip={`${done.ok ? 'Finished' : 'Failed'} · ${Math.max(1, Math.round(done.ms / 1000))} s`}>
          <Icon name={done.ok ? 'check' : 'alertCircle'} size={9} stroke={2.4} />
        </span>
      )}
      {show && st && (
        <span class="tab-git" data-tip={`${st.branch ?? st.head} · ${tone === 'clean' ? 'clean' : tone === 'conflict' ? 'conflicts' : 'uncommitted changes'}`}>
          <Icon name="gitBranch" size={10} />
          <span class="tab-git-name">{st.branch ?? st.head}</span>
          <i class={`gdot is-${tone}`} />
        </span>
      )}
    </>
  );
}
