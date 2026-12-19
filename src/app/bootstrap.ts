import { render, h } from 'preact';
import { getBackend } from '../backend';
import { mockWindowStore } from '../backend/mock/mockWindow';
import { addTab, createTab, emptyWorkspace } from '../layout/workspace';
import { installRuntime } from '../theme/runtime';
import { App } from '../ui/App';
import { newTab } from './actions';
import { registerAppCommands } from './appCommands';
import { registerGitCommands } from '../git/gitCommands';
import { installGit } from '../git/gitService';
import { setController, WorkspaceController } from './controller';
import { DEBUG } from './debugFlag';
import { installErrorToasts } from './errors';
import { markOnce } from './perf';
import { preloadLazyChunks } from './preload';
import { installVisibility } from './visibility';
import { onPromptReady } from '../terminal/shellIntegration';
import { installGlobalKeybindings } from './keybindings';
import { installPersistence, restoreWorkspace } from './persistence';
import { initProfiles } from './profiles';
import { initSettings, updateSettings } from './settings';
import type { Backend } from '../backend/types';
import { appStore } from './store';
import { openModal } from './ui';

function maybeOfferExplorer(backend: Backend): void {
  if (backend.kind !== 'tauri') return;
  const current = appStore.get().settings;
  if (current.explorerHintDismissed) return;
  void backend.system.explorerIntegration.status().then((enabled) => {
    if (enabled) { updateSettings({ explorerHintDismissed: true }); return; }
    if (!window.confirm('Enable “Open Kekenik Terminal here” in Windows Explorer? You can change this later in Settings → General.')) {
      updateSettings({ explorerHintDismissed: true }); return;
    }
    return backend.system.explorerIntegration.set(true).then(() => updateSettings({ explorerIntegration: true, explorerHintDismissed: true }));
  }).catch(() => updateSettings({ explorerHintDismissed: true }));
}

export async function bootstrap(): Promise<void> {
  const backend = getBackend();
  installVisibility();
  installErrorToasts();
  await initSettings(backend);
  installRuntime();

  // reflect window state on <html> so CSS can react (maximized / closed / minimized)
  const root = document.documentElement;
  appStore.subscribe((s) => {
    root.classList.toggle('is-maximized', s.maximized);
    root.classList.toggle('is-closed', s.closed);
  });
  appStore.set({ backendKind: backend.kind, maximized: await backend.window.isMaximized() });
  backend.window.onMaximizeChange((m) => appStore.set({ maximized: m }));
  if (backend.kind === 'mock') {
    mockWindowStore.subscribe((s) => {
      appStore.set({ closed: s.closed });
      root.classList.toggle('is-minimized', s.minimized);
    });
  }

  let controller: WorkspaceController | null = null;
  const onReopen = () => {
    mockWindowStore.set({ closed: false });
    if (!appStore.get().workspace.tabs.length) newTab(); else controller?.focusActive();
  };
  render(h(App, { backend, onReopen }), document.getElementById('root')!);
  if (backend.kind === 'tauri') {
    void import('./native').then((m) => m.installNativeShell(backend));
    requestAnimationFrame(() => maybeOfferExplorer(backend));
  }
  const host = document.getElementById('pane-host')!;

  await initProfiles(backend);
  controller = new WorkspaceController(host, backend);
  setController(controller);
  registerAppCommands(backend);
  registerGitCommands();
  installGlobalKeybindings();

  const { settings, defaultProfileId } = appStore.get();
  const restored = settings.restoreSession ? await restoreWorkspace(backend) : null;
  if (restored && settings.restoreScrollback) controller.setRestore(restored.scrollback);
  const workspace = restored?.ws ?? addTab(emptyWorkspace, createTab(defaultProfileId));
  appStore.set({ workspace, ready: true });
  controller.start();
  backend.system.onOpenRequest((request) => {
    if (request.cwd || request.profileId) newTab(request.profileId, request.cwd);
    controller?.focusActive();
  });
  installGit(backend);
  installPersistence(backend, controller);
  if (!settings.onboarded) openModal({ kind: 'onboarding' });
  if (DEBUG) void import('./debugStats').then((m) => { if (controller) m.installDebugStats(controller); });
  // after the first prompt: mark it and fetch every lazy chunk ONCE, in idle slices (fallback timer for shells without OSC 133)
  const firstPrompt = (): void => { offPrompt(); window.clearTimeout(promptFallback); markOnce('first-prompt'); preloadLazyChunks(settings.onboarded); };
  const offPrompt = onPromptReady(firstPrompt);
  const promptFallback = window.setTimeout(firstPrompt, 6000);
  window.addEventListener('focus', () => controller?.focusActive());
}
