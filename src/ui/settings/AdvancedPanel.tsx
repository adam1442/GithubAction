import { useRef, useState } from 'preact/hooks';
import { migrateSettings, validateSettings, type Settings } from '../../app/settingsSchema';
import { flushSettings, replaceSettings, resetSettings, updateSettings } from '../../app/settings';
import { appStore } from '../../app/store';
import { toast } from '../Toasts';
import { getBackend } from '../../backend';
import { Icon } from '../icons';
import { Select, Switch } from './controls';
import { copyText, downloadText, pickTextFile } from './files';

interface Issue { line: number; message: string }

const editable = (s: Settings): string => { const { customThemes: _t, ...rest } = s; return JSON.stringify(rest, null, 2); };

/** Parses + validates the text. `line` is 0-based. */
function check(text: string): { issues: Issue[]; value?: Settings } {
  let parsed: unknown;
  try { parsed = JSON.parse(text); } catch (err) {
    const msg = String((err as Error).message);
    const lc = /line (\d+) column (\d+)/.exec(msg);
    const pos = /position (\d+)/.exec(msg);
    const line = lc ? +lc[1] - 1 : pos ? text.slice(0, +pos[1]).split('\n').length - 1 : 0;
    return { issues: [{ line, message: `Invalid JSON — ${msg.replace(/^JSON\.parse: /, '')}` }] };
  }
  const { value, errors } = validateSettings(migrateSettings({ ...(parsed as object), customThemes: appStore.get().settings.customThemes }));
  const lines = text.split('\n');
  const issues = errors.map((e) => {
    const leaf = e.path.split('.').pop() ?? '';
    const at = lines.findIndex((l) => l.includes(`"${leaf}"`));
    return { line: Math.max(0, at), message: `${e.path || 'root'}: ${e.message}` };
  });
  return { issues, value };
}

export function AdvancedPanel() {
  const [text, setText] = useState(() => editable(appStore.get().settings));
  const [state, setState] = useState<{ issues: Issue[] }>({ issues: [] });
  const [armed, setArmed] = useState(false);
  const [diag, setDiag] = useState(() => appStore.get().settings.diagnosticsLog);
  const [keepActive, setKeepActive] = useState(() => appStore.get().settings.keepRenderingActiveInBackground);
  const [bufferMb, setBufferMb] = useState(() => String(appStore.get().settings.backgroundBufferMB));
  const openPath = getBackend().system.openPath;
  const mirror = useRef<HTMLPreElement>(null);

  const onText = (t: string): void => {
    setText(t);
    const res = check(t);
    setState({ issues: res.issues });
    if (!res.issues.length && res.value) updateSettings({ ...res.value, customThemes: appStore.get().settings.customThemes });
  };
  const bad = new Set(state.issues.map((i) => i.line));
  const full = (): string => JSON.stringify(appStore.get().settings, null, 2);

  return (
    <div class="adv">
      <div class="adv-bar">
        <span class={`adv-status ${state.issues.length ? 'is-bad' : 'is-good'}`}>
          <Icon name={state.issues.length ? 'alertCircle' : 'checkCircle'} size={14} />
          {state.issues.length ? `${state.issues.length} problem${state.issues.length > 1 ? 's' : ''} — not applied` : 'Valid · changes apply live'}
        </span>
        <span class="foot-spacer" />
        <button type="button" class="btn-ghost is-sm" onClick={() => { setText(editable(appStore.get().settings)); setState({ issues: [] }); }}><Icon name="rotateCcw" size={14} /> Reload</button>
        <button type="button" class="btn-ghost is-sm" onClick={() => downloadText('kekenik-settings.json', full())}><Icon name="download" size={14} /> Export</button>
        <button type="button" class="btn-ghost is-sm" onClick={() => void copyText(full()).then(() => toast('Settings JSON copied', 'success', { duration: 1400 }))}><Icon name="clipboard" size={14} /> Copy</button>
        <button type="button" class="btn-ghost is-sm" onClick={async () => {
          const t = await pickTextFile('.json,application/json');
          if (t === null) return;
          try {
            const { value, errors } = validateSettings(migrateSettings(JSON.parse(t)));
            replaceSettings({ ...value, onboarded: true });
            setText(editable(appStore.get().settings));
            setState({ issues: [] });
            toast(errors.length ? `Imported with ${errors.length} ignored entr${errors.length > 1 ? 'ies' : 'y'}` : 'Settings imported', errors.length ? 'warn' : 'success', { duration: 2400 });
          } catch { toast('That file is not valid JSON', 'danger'); }
        }}><Icon name="upload" size={14} /> Import</button>
      </div>
      <div class="adv-editor">
        <pre ref={mirror} class="adv-mirror" aria-hidden="true">{text.split('\n').map((l, i) => <span key={i} class={bad.has(i) ? 'is-err' : ''}>{l || ' '}{'\n'}</span>)}</pre>
        <textarea class="adv-text" spellcheck={false} value={text} aria-label="Settings JSON" aria-invalid={state.issues.length > 0}
          onInput={(e) => onText((e.currentTarget as HTMLTextAreaElement).value)}
          onScroll={(e) => { const t = e.currentTarget as HTMLTextAreaElement; if (mirror.current) { mirror.current.scrollTop = t.scrollTop; mirror.current.scrollLeft = t.scrollLeft; } }} />
      </div>
      {state.issues.length > 0 && (
        <ul class="adv-issues">{state.issues.map((i, k) => <li key={k}><code>Line {i.line + 1}</code> {i.message}</li>)}</ul>
      )}
      <div class="adv-diag">
        <div>
          <h4>Spawn log</h4>
          <p>Every shell start is recorded in <code>KekenikData\logs\spawn.log</code> (profile, executable, arguments, environment variable names, exit code, last output of a shell that dies early). Values and typed input are never logged. Capped at 1 MB.</p>
        </div>
        <div class="adv-diag-actions">
          <Switch label="Write the spawn log" on={diag} onChange={(v) => { setDiag(v); updateSettings({ diagnosticsLog: v }); }} />
          <button type="button" class="btn-ghost" disabled={!openPath} data-tip={openPath ? undefined : 'Desktop app only'} onClick={() => { void openPath?.('logs').catch(() => toast('Could not open the log folder', 'warn', { duration: 2500 })); }}><Icon name="folder" size={14} /> Open log folder</button>
        </div>
      </div>
      <div class="adv-diag">
        <div>
          <h4>Keep working in the background</h4>
          <p>Stops the web engine from slowing down a window that is covered, minimised or unfocused (WebView2 flags: no timer throttling, no renderer backgrounding, no occlusion detection). Commands never depend on it — Kekenik also keeps reading every shell into a background buffer — but tab badges and notifications stay instant. Restart the app to apply.</p>
        </div>
        <div class="adv-diag-actions">
          <Switch label="Keep rendering active in the background" on={keepActive} onChange={(v) => { setKeepActive(v); updateSettings({ keepRenderingActiveInBackground: v }); flushSettings(); }} />
        </div>
      </div>
      <div class="adv-diag">
        <div>
          <h4>Background buffer</h4>
          <p>While the window is hidden each terminal keeps collecting its output here, so long-running commands never wait for the screen. Everything is replayed in order when you come back. Applies to new sessions.</p>
        </div>
        <div class="adv-diag-actions">
          <Select label="Background buffer per terminal" value={bufferMb} width={160} options={['16', '64', '128', '256', '512'].map((v) => ({ value: v, label: `${v} MB` }))} onChange={(v) => { setBufferMb(v); updateSettings({ backgroundBufferMB: Number(v) }); flushSettings(); }} />
        </div>
      </div>
      <div class="adv-danger">
        <div><h4>Reset all settings</h4><p>Restores every setting to its default. Themes you created are removed. Profiles and tabs are kept.</p></div>
        <button type="button" class={`btn-ghost is-danger ${armed ? 'is-armed' : ''}`} onBlur={() => setArmed(false)} onClick={() => {
          if (!armed) { setArmed(true); return; }
          resetSettings();
          setText(editable(appStore.get().settings));
          setState({ issues: [] });
          setArmed(false);
          toast('Settings reset to defaults', 'info', { duration: 2000 });
        }}><Icon name="trash" size={14} /> {armed ? 'Click again to confirm' : 'Reset all'}</button>
      </div>
    </div>
  );
}
