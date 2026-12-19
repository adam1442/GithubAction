import { useEffect, useState } from 'preact/hooks';
import { getBackend } from '../../backend';
import { toast } from '../Toasts';
import { Icon } from '../icons';
import { Switch } from './controls';

/** Reads and toggles the HKCU Explorer entries; shows which exe the entry points to. */
function useExplorerIntegration(enabled: boolean) {
  const backend = getBackend();
  const [on, setOn] = useState(false);
  const [busy, setBusy] = useState(false);
  const [exe, setExe] = useState<string | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    backend.system.explorerIntegration.status().then((v) => { if (live) setOn(v); }).catch(() => undefined);
    backend.system.exePath?.().then((p) => { if (live) setExe(p); }).catch(() => undefined);
    return () => { live = false; };
  }, [enabled]);
  const change = (value: boolean): void => {
    setBusy(true);
    backend.system.explorerIntegration.set(value)
      .then(() => {
        setOn(value);
        toast(value ? 'Added “Open Kekenik Terminal here” to Explorer.' : 'Removed the Explorer entry.', 'success');
      })
      .catch((err: unknown) => toast(err instanceof Error ? err.message : 'Could not change the Explorer entry.', 'danger'))
      .finally(() => setBusy(false));
  };
  return { on, busy, exe, change };
}

export function ExplorerIntegrationControl({ web }: { web: boolean }) {
  const { on, busy, exe, change } = useExplorerIntegration(!web);
  return (
    <span class="k-explorer">
      <Switch label="Windows Explorer integration" on={on && !web} disabled={web || busy} onChange={change} />
      {exe && !web ? <span class="k-exe" title={exe}>{exe}</span> : null}
    </span>
  );
}

/** First-run offer (shown inside the onboarding dialog, desktop app only). */
export function ExplorerHint() {
  const supported = getBackend().system.explorerIntegration.supported;
  const { on, busy, change } = useExplorerIntegration(supported);
  if (!supported) return null;
  return (
    <section class="ob-explorer">
      <span class="ob-explorer-icon"><Icon name="folder" size={18} /></span>
      <span class="ob-explorer-text">
        <strong>Open Kekenik Terminal from Explorer</strong>
        <span>Adds “Open Kekenik Terminal here” to the right-click menu. Current user only, easy to remove in Settings.</span>
      </span>
      <Switch label="Add Kekenik Terminal to the Explorer context menu" on={on} disabled={busy} onChange={change} />
    </section>
  );
}
