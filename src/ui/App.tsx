import type { Backend } from '../backend/types';
import { closeModal } from '../app/ui';
import { Titlebar } from './Titlebar';
import { StatusBar } from './StatusBar';
import { LogoMark } from './Logo';
import { Icon } from './icons';
import { MenuHost } from './Menu';
import { ModalHost } from './ModalHost';
import { ErrorBoundary } from './ErrorBoundary';
import { GitDock, GitOverlays } from './git/GitChrome';

export function App({ backend, onReopen }: { backend: Backend; onReopen(): void }) {
  return (
    <>
      <div class="desktop" />
      <div class="window" role="application" aria-label="Kekenik Terminal">
        <ErrorBoundary label="Title bar"><Titlebar backend={backend} /></ErrorBoundary>
        <div class="work-area">
          <main class="pane-host" id="pane-host" />
          <ErrorBoundary label="Source control"><GitDock /></ErrorBoundary>
        </div>
        <ErrorBoundary label="Status bar"><StatusBar /></ErrorBoundary>
      </div>
      <ErrorBoundary label="Menu"><MenuHost /></ErrorBoundary>
      <ErrorBoundary label="Dialog" floating onReset={closeModal}><ModalHost /></ErrorBoundary>
      <ErrorBoundary label="Source control overlay" floating><GitOverlays /></ErrorBoundary>
      <div class="closed-screen" role="dialog" aria-label="Window closed">
        <div class="closed-card">
          <LogoMark size={44} />
          <h1>Window closed</h1>
          <p>Kekenik Terminal was closed. In the desktop app this ends the session — here it is a simulated window.</p>
          <button class="btn-primary" onClick={onReopen}>
            <Icon name="power" size={15} stroke={2} />
            Reopen window
          </button>
        </div>
      </div>
    </>
  );
}
