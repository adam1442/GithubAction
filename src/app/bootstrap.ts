import { render, h } from 'preact';
import { getBackend } from '../backend';
import { mockWindowStore } from '../backend/mock/mockWindow';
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
import { installDesktop, requestProfileId } from './desktop';
import { onPromptReady } from '../terminal/shellIntegration';
import { installGlobalKeybindings } from './keybindings';
import { installPersistence, restoreWorkspace, saveWorkspaceNow } from './persistence';
import { decideStartupWorkspace } from './startup';
import { markLeaves } from './spawnCwd';
import { initProfiles } from './profiles';
import { initSettings } from './settings';
import { installWindowChrome } from './windowChrome';
import { appStore } from './store';
import { openModal } from './ui';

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
  installWindowChrome(backend);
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
  const host = document.getElementById('pane-host')!;

  await initProfiles(backend);
  controller = new WorkspaceController(host, backend);
  setController(controller);
  registerAppCommands(backend);
  registerGitCommands();
  installGlobalKeybindings();

  // strictly ordered: settings are loaded (above) → the first-launch request is taken → startup is decided → only then tabs exist
  const { settings, defaultProfileId } = appStore.get();
  const openRequest = (await backend.system.takeInitialOpenRequest?.()) ?? null;
  const saved = settings.startupMode === 'restore' ? await restoreWorkspace(backend) : null;
  const decision = decideStartupWorkspace({ settings, saved, openRequest, defaultProfileId, resolveProfileId: (w) => requestProfileId(w) ?? defaultProfileId });
  for (const c of decision.created) markLeaves([c.leafId], c.origin, c.cwdSource);
  if (decision.scrollback) controller.setRestore(decision.scrollback);
  appStore.set({ workspace: decision.workspace, ready: true });
  if (decision.discardSaved) await saveWorkspaceNow(backend, decision.workspace);
  backend.system.logStartup?.(decision.kind, decision.workspace.tabs.length);
  controller.start();
  installGit(backend);
  installDesktop(backend);
  installPersistence(backend, controller);
  if (!settings.onboarded) openModal({ kind: 'onboarding' });
  if (DEBUG) void import('./debugStats').then((m) => { if (controller) m.installDebugStats(controller); });
  // after the first prompt: mark it and fetch every lazy chunk ONCE, in idle slices (fallback timer for shells without OSC 133)
  const firstPrompt = (): void => { offPrompt(); window.clearTimeout(promptFallback); markOnce('first-prompt'); preloadLazyChunks(settings.onboarded); };
  const offPrompt = onPromptReady(firstPrompt);
  const promptFallback = window.setTimeout(firstPrompt, 6000);
  window.addEventListener('focus', () => controller?.focusActive());
}
