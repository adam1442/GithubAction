/** Lazy chunks are fetched/parsed ONCE, in idle slices, after the first prompt. Never repeated. */
let started = false;

const idle = (fn: () => void): void => {
  if (typeof window.requestIdleCallback === 'function') window.requestIdleCallback(fn, { timeout: 3000 });
  else window.setTimeout(fn, 250);
};

export function preloadLazyChunks(onboarded: boolean): void {
  if (started) return;
  started = true;
  const loaders: (() => Promise<unknown>)[] = [
    () => import('../ui/CommandPalette'),
    () => import('../ui/settings/SettingsView'),
    () => import('../ui/git/GitPanel'),
    () => import('../ui/git/BranchSwitcher'),
    () => import('../ui/git/DiffViewer'),
    () => import('../ui/ShortcutsModal'),
    () => import('../ui/ProfilesModal'),
    () => import('../ui/ProfileEditor'),
    ...(onboarded ? [] : [() => import('../ui/Onboarding')]),
  ];
  let i = 0;
  const next = (): void => {
    const load = loaders[i++];
    if (!load) return;
    load().catch(() => undefined).finally(() => idle(next));
  };
  idle(next);
}
