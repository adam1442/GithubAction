import { getCurrentWindow } from '@tauri-apps/api/window';
import type { Backend } from '../backend/types';
import { toast } from '../ui/Toasts';
import { newTab } from './actions';
import { getController } from './controller';
import { visibleProfiles } from './profiles';
import { appStore } from './store';

/** Everything that only exists in the desktop shell: native feel, resize edges, file drops, Explorer / second-instance requests, blur. */
export function installDesktop(backend: Backend): void {
  if (backend.kind !== 'tauri') return;
  document.documentElement.classList.add('is-desktop');
  installNativeFeel();
  installResizeEdges();
  installFileDrop(backend);
  installOpenRequests(backend);
  installWindowEffect(backend);
  signalReady(backend);
}

/** No browser behaviour: no context menu, zoom, reload, print/save/view-source or history keys (release builds). */
function installNativeFeel(): void {
  // bubble phase: the app's own menus/handlers already ran and called preventDefault when they wanted the event
  window.addEventListener('contextmenu', (e) => { if (!e.defaultPrevented) e.preventDefault(); });
  window.addEventListener('wheel', (e) => { if (e.ctrlKey) e.preventDefault(); }, { passive: false });
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => e.preventDefault());
  if (!import.meta.env.PROD) return;
  const BLOCKED_CTRL = new Set(['r', 'p', 's', 'u', 'f', 'g', 'o', 'j', '+', '-', '=', '0']);
  window.addEventListener('keydown', (e) => {
    const k = e.key.toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;
    const blocked =
      k === 'f5' || k === 'f12' || k === 'f7' ||
      (ctrl && BLOCKED_CTRL.has(k)) ||
      (ctrl && e.shiftKey && (k === 'i' || k === 'r')) ||
      (e.altKey && (k === 'arrowleft' || k === 'arrowright') && !ctrl);
    // only the browser default is cancelled; xterm / app shortcuts have already seen the event
    if (blocked) e.preventDefault();
  });
}

const EDGES: [string, 'North' | 'South' | 'East' | 'West' | 'NorthEast' | 'NorthWest' | 'SouthEast' | 'SouthWest'][] = [
  ['n', 'North'], ['s', 'South'], ['e', 'East'], ['w', 'West'], ['ne', 'NorthEast'], ['nw', 'NorthWest'], ['se', 'SouthEast'], ['sw', 'SouthWest'],
];

/** The frameless window has no native border: thin invisible hit zones start a native resize drag. */
function installResizeEdges(): void {
  const host = document.createElement('div');
  host.className = 'k-edges';
  host.setAttribute('aria-hidden', 'true');
  const win = getCurrentWindow();
  for (const [id, dir] of EDGES) {
    const el = document.createElement('div');
    el.className = `k-edge k-edge-${id}`;
    el.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      void win.startResizeDragging(dir).catch(() => undefined);
    });
    host.append(el);
  }
  document.body.append(host);
}

function installFileDrop(backend: Backend): void {
  backend.system.onFileDrop?.((paths, pos) => {
    if (!paths.length) return;
    const dpr = window.devicePixelRatio || 1;
    const leafId = document.elementFromPoint(pos.x / dpr, pos.y / dpr)?.closest<HTMLElement>('[data-pane]')?.dataset.pane;
    const controller = getController();
    const view = (leafId ? controller.viewOfLeaf(leafId) : null) ?? controller.focusedTerminal();
    if (!view) return;
    void (backend.system.pathKinds?.(paths) ?? Promise.resolve([] as boolean[]))
      .catch(() => [] as boolean[])
      .then((dirs) => view.dropPaths(paths, dirs));
  });
}

function installOpenRequests(backend: Backend): void {
  backend.system.onOpenRequest((request) => {
    const wanted = request.profileId?.trim().toLowerCase();
    const profile = wanted ? visibleProfiles().find((p) => p.id.toLowerCase() === wanted || p.name.toLowerCase() === wanted) : undefined;
    if (wanted && !profile) toast(`Profile “${request.profileId}” was not found. Using the default profile.`, 'warn');
    newTab(profile?.id, request.cwd);
  });
}

/** Settings → Appearance → Background blur drives Acrylic on the native window (off by default). */
function installWindowEffect(backend: Backend): void {
  let applied: 'none' | 'acrylic' = 'none';
  appStore.subscribe((s) => {
    const wanted = s.settings.backgroundBlur ? 'acrylic' : 'none';
    if (wanted === applied) return;
    applied = wanted;
    void backend.window.setEffect?.(wanted).catch(() => toast('Background blur is not supported on this system.', 'warn'));
  });
  if (appStore.get().settings.backgroundBlur) {
    applied = 'acrylic';
    void backend.window.setEffect?.('acrylic').catch(() => undefined);
  }
}

/** The native window is created hidden; show it after the first paint (the Rust side also has a 10 s safety net). */
function signalReady(backend: Backend): void {
  let done = false;
  const ready = (): void => {
    if (done) return;
    done = true;
    void backend.system.appReady?.();
  };
  window.requestAnimationFrame(() => window.setTimeout(ready, 0));
  window.setTimeout(ready, 1200);
}
