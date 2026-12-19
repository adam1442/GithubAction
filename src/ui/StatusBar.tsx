import { toggleFocusedZoom } from '../app/actions';
import { runCommand } from '../app/commands';
import { termStatus } from '../terminal/termStatus';
import { profileOrDefault } from '../app/profiles';
import { appStore } from '../app/store';
import { findLeaf, leaves } from '../layout/paneTree';
import { activeTab } from '../layout/workspace';
import { compactPath } from '../terminal/cwd';
import { paneShell } from '../terminal/shellIntegration';
import { Icon } from './icons';
import { GitSegment } from './git/GitChrome';
import { useStore } from './hooks';

export function StatusBar() {
  const ws = useStore(appStore, (s) => s.workspace);
  useStore(appStore, (s) => s.profiles);
  const cols = useStore(appStore, (s) => s.cols);
  const rows = useStore(appStore, (s) => s.rows);
  const kind = useStore(appStore, (s) => s.backendKind);
  const ts = useStore(termStatus, (x) => x);
  const rtlMode = useStore(appStore, (x) => x.settings.rtlParagraph);
  const showCwd = useStore(appStore, (s) => s.settings.showCwdInStatusBar);
  const tab = activeTab(ws);
  const leaf = tab ? findLeaf(tab.root, tab.focusedPaneId) : null;
  const reported = useStore(paneShell, (s) => (leaf ? s[leaf.id]?.cwd : null));
  const cwd = reported ?? leaf?.cwd ?? null;
  const profile = leaf ? profileOrDefault(leaf.profileId) : undefined;
  const panes = tab ? leaves(tab.root).length : 0;

  return (
    <footer class="statusbar">
      <div class="sb-group">
        {profile && (
          <div class="sb-item sb-profile" style={`--profile-color:${profile.color ?? ''}`}>
            <Icon name={profile.icon ?? 'terminal'} size={13} />
            <span>{profile.name}</span>
          </div>
        )}
        {showCwd && cwd && (
          <button class="sb-item sb-cwd" data-tip={`${cwd} · click to copy`} aria-label={`Current directory ${cwd}. Copy path`} onClick={() => void runCommand('cwd.copy')}>
            <Icon name="folder" size={12} />
            <bdi>{compactPath(cwd)}</bdi>
          </button>
        )}
        {panes > 1 && (
          <button class="sb-item sb-panes" aria-label={tab?.zoomedPaneId ? 'Restore zoomed pane' : 'Zoom pane'} onClick={toggleFocusedZoom}>
            <Icon name={tab?.zoomedPaneId ? 'minimize2' : 'columns'} size={12} />
            {tab?.zoomedPaneId ? `Zoomed · ${panes} panes` : `${panes} panes`}
          </button>
        )}
      </div>
      <div class="sb-center" data-slot="git"><GitSegment /></div>
      <div class="sb-group">
        {ts.rtl && (
          <button class="sb-item sb-rtl" data-tip="RTL paragraph mode · Ctrl+Alt+R" onClick={() => void runCommand('rtl.cycle')}>
            RTL: {rtlMode === 'auto' ? 'Auto' : rtlMode === 'rtl' ? 'Force RTL' : 'LTR'}
          </button>
        )}
        {ts.mouse && <div class="sb-item sb-mouse" data-tip="The app owns the mouse — hold Shift to select text">Mouse: app</div>}
        {cols > 0 && <div class="sb-item">{cols}×{rows}</div>}
        <div class="sb-item">UTF-8</div>
        {kind === 'mock' && (
          <div class="sb-item sb-badge">
            <span class="sb-dot" />
            Web Preview · simulated shell
          </div>
        )}
      </div>
    </footer>
  );
}
