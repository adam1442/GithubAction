import { useEffect, useState } from 'preact/hooks';
import { getBackend } from '../../backend';
import { Switch } from './controls';

/** Native-only Explorer row; the path is read from the running portable executable. */
export function ExplorerIntegrationControl({ web, on, onChange }: { web: boolean; on: boolean; onChange(v: boolean): void }) {
  const [path, setPath] = useState('');
  useEffect(() => {
    if (web) return;
    let live = true;
    void getBackend().system.explorerIntegration.path().then((value) => { if (live) setPath(value); }).catch(() => undefined);
    return () => { live = false; };
  }, [web]);
  return (
    <div class="k-stack">
      <Switch label="Open Kekenik Terminal here" on={on} disabled={web} onChange={onChange} />
      <code class="native-path">{web ? 'Windows Explorer integration is available in the desktop app.' : path || 'Detecting portable executable…'}</code>
    </div>
  );
}
