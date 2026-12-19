import { useRef, useState } from 'preact/hooks';
import type { ProfileDef } from '../backend/types';
import { SWATCHES } from '../app/palette';
import { deleteProfile, getProfile, newProfileId, saveProfile, setDefaultProfile } from '../app/profiles';
import { appStore } from '../app/store';
import { closeModal, openModal } from '../app/ui';
import { allThemes } from '../theme/themeStore';
import { toast } from './Toasts';
import { Icon, PROFILE_ICONS } from './icons';
import { useStore } from './hooks';
import { Modal } from './Modal';

interface Draft {
  name: string; command: string; args: string[]; cwd: string; env: { k: string; v: string }[];
  icon: string; color: string; accent: string; themeId: string; fontSize: string; hidden: boolean; makeDefault: boolean;
}

const ENV_KEY = /^[A-Za-z_][A-Za-z0-9_]*$/;

function Switch({ on, onChange, label, disabled }: { on: boolean; onChange(v: boolean): void; label: string; disabled?: boolean }) {
  return <button type="button" role="switch" aria-checked={on} aria-label={label} disabled={disabled} class={`switch${on ? ' is-on' : ''}`} onClick={() => onChange(!on)}><i /></button>;
}

function Swatches({ value, onChange, allowNone, label }: { value: string; onChange(v: string): void; allowNone?: boolean; label: string }) {
  return (
    <div class="pe-swatches" role="radiogroup" aria-label={label}>
      {allowNone && <button type="button" role="radio" aria-checked={!value} aria-label="Default" class={`swatch is-none${!value ? ' is-on' : ''}`} onClick={() => onChange('')}><Icon name="x" size={11} stroke={2} /></button>}
      {SWATCHES.map((s) => <button type="button" key={s.id} role="radio" aria-checked={value === s.hex} aria-label={s.name} class={`swatch${value === s.hex ? ' is-on' : ''}`} style={`--sw:${s.hex}`} onClick={() => onChange(s.hex)} />)}
    </div>
  );
}

function ChipInput({ values, onChange, placeholder }: { values: string[]; onChange(v: string[]): void; placeholder: string }) {
  const [text, setText] = useState('');
  const commit = () => { const t = text.trim(); if (t) { onChange([...values, t]); setText(''); } };
  return (
    <div class="chips">
      {values.map((a, i) => (
        <span key={`${a}-${i}`} class="chip">{a}<button type="button" tabIndex={-1} aria-label={`Remove ${a}`} onClick={() => onChange(values.filter((_, j) => j !== i))}><Icon name="x" size={10} stroke={2} /></button></span>
      ))}
      <input
        value={text} placeholder={values.length ? '' : placeholder} spellcheck={false} aria-label="Arguments"
        onInput={(e) => setText((e.currentTarget as HTMLInputElement).value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && text.trim()) { e.preventDefault(); commit(); }
          else if (e.key === 'Backspace' && !text && values.length) onChange(values.slice(0, -1));
        }}
      />
    </div>
  );
}

export function ProfileEditor({ profileId, back }: { profileId: string | null; back?: boolean }) {
  const existing = profileId ? getProfile(profileId) : undefined;
  const detected = !!existing?.detected;
  const profiles = useStore(appStore, (s) => s.profiles);
  const defaultId = useStore(appStore, (s) => s.defaultProfileId);
  const [d, setD] = useState<Draft>(() => ({
    name: existing?.name ?? '', command: existing?.command ?? '', args: existing?.args ?? [], cwd: existing?.cwd ?? '',
    env: Object.entries(existing?.env ?? {}).map(([k, v]) => ({ k, v })),
    icon: existing?.icon ?? 'terminal', color: existing?.color ?? SWATCHES[0].hex, accent: existing?.accent ?? '', themeId: existing?.themeId ?? '',
    fontSize: existing?.fontSize ? String(existing.fontSize) : '', hidden: !!existing?.hidden, makeDefault: !!existing && existing.id === defaultId,
  }));
  const [tried, setTried] = useState(false);
  const [touched, setTouched] = useState<Record<string, boolean>>({});
  const [confirmDelete, setConfirmDelete] = useState(false);
  const formRef = useRef<HTMLDivElement>(null);
  const set = <K extends keyof Draft>(k: K, v: Draft[K]) => setD((p) => ({ ...p, [k]: v }));
  const touch = (k: string) => setTouched((t) => (t[k] ? t : { ...t, [k]: true }));

  const errors: Record<string, string> = {};
  const name = d.name.trim();
  if (!name) errors.name = 'Give the profile a name.';
  else if (name.length > 40) errors.name = 'Keep the name under 40 characters.';
  else if (profiles.some((p) => p.id !== existing?.id && p.name.toLowerCase() === name.toLowerCase())) errors.name = 'Another profile already uses this name.';
  if (!detected && !d.command.trim()) errors.command = 'Enter the executable to run.';
  if (d.fontSize && !(Number(d.fontSize) >= 9 && Number(d.fontSize) <= 28 && Number.isInteger(Number(d.fontSize)))) errors.fontSize = 'Use a whole number from 9 to 28.';
  const keys = d.env.map((r) => r.k.trim());
  if (d.env.some((r, i) => (r.k || r.v) && !ENV_KEY.test(keys[i]))) errors.env = 'Variable names use letters, digits and underscores, and cannot start with a digit.';
  else if (new Set(keys.filter(Boolean)).size !== keys.filter(Boolean).length) errors.env = 'Each variable name can only appear once.';
  if (d.hidden && (d.makeDefault || existing?.id === defaultId)) errors.hidden = 'The default profile cannot be hidden.';
  const show = (k: string) => (tried || touched[k] ? errors[k] : undefined);

  const close = () => (back ? openModal({ kind: 'profiles' }) : closeModal());
  const save = () => {
    setTried(true);
    if (Object.keys(errors).length) {
      queueMicrotask(() => formRef.current?.querySelector<HTMLElement>('.is-invalid input, .is-invalid .chips input')?.focus());
      return;
    }
    const env: Record<string, string> = {};
    d.env.forEach((r) => { if (r.k.trim()) env[r.k.trim()] = r.v; });
    const base: ProfileDef = existing ?? { id: newProfileId(), name, kind: 'custom', command: '', args: [], detected: false };
    const def: ProfileDef = {
      ...base, name, command: detected ? base.command : d.command.trim(), args: d.args, cwd: d.cwd.trim() || undefined,
      env: Object.keys(env).length ? env : undefined, icon: d.icon, color: d.color, accent: d.accent || undefined,
      themeId: d.themeId || undefined, fontSize: d.fontSize ? Number(d.fontSize) : undefined, hidden: d.hidden || undefined,
    };
    saveProfile(def);
    if (d.makeDefault) setDefaultProfile(def.id);
    toast(existing ? `Saved “${name}”` : `Created “${name}”`, 'success', { duration: 1600 });
    close();
  };

  const field = (key: string, label: string, control: preact.ComponentChildren, hint?: string) => (
    <div class={`field${show(key) ? ' is-invalid' : ''}`}>
      <label>{label}</label>
      {control}
      {show(key) ? <p class="field-error" role="alert"><Icon name="alertCircle" size={12} />{show(key)}</p> : hint ? <p class="field-hint">{hint}</p> : null}
    </div>
  );

  return (
    <Modal
      title={existing ? 'Edit profile' : 'New profile'} subtitle={detected ? 'Detected automatically — the command is managed for you.' : 'Define how a shell starts.'}
      icon="terminalSquare" width={640} onClose={close} onSubmit={save}
      headerExtra={<span class="pe-preview" style={`--c:${d.color}`}><Icon name={d.icon} size={14} /><b>{name || 'Untitled'}</b></span>}
      footer={
        <>
          {existing && !detected ? (
            <button type="button" class={`btn-ghost is-danger${confirmDelete ? ' is-armed' : ''}`} onBlur={() => setConfirmDelete(false)}
              onClick={() => { if (confirmDelete) { deleteProfile(existing.id); close(); } else setConfirmDelete(true); }}>
              <Icon name="trash" size={14} />{confirmDelete ? 'Click again to delete' : 'Delete'}
            </button>
          ) : <span />}
          <span class="foot-spacer" />
          <button type="button" class="btn-ghost" onClick={close}>Cancel</button>
          <button type="submit" class="btn-primary is-sm"><Icon name="check" size={14} stroke={2} />Save profile</button>
        </>
      }
    >
      <div class="pe" ref={formRef}>
        <div class="pe-row">
          {field('name', 'Name', <input data-autofocus class="input" value={d.name} placeholder="e.g. Dev server" maxLength={60} spellcheck={false} onInput={(e) => set('name', (e.currentTarget as HTMLInputElement).value)} onBlur={() => touch('name')} />)}
        </div>
        <div class="pe-row is-2">
          <div class="field"><label>Icon</label>
            <div class="icon-grid" role="radiogroup" aria-label="Icon">
              {PROFILE_ICONS.map((n) => <button type="button" key={n} role="radio" aria-checked={d.icon === n} aria-label={n} class={`icon-opt${d.icon === n ? ' is-on' : ''}`} style={`--c:${d.color}`} onClick={() => set('icon', n)}><Icon name={n} size={16} /></button>)}
            </div>
          </div>
          <div class="field"><label>Icon color</label><Swatches value={d.color} onChange={(v) => set('color', v)} label="Icon color" /></div>
        </div>
        {field('command', 'Command', <input class="input mono" value={d.command} disabled={detected} placeholder="C:\Program Files\PowerShell\7\pwsh.exe" spellcheck={false} onInput={(e) => set('command', (e.currentTarget as HTMLInputElement).value)} onBlur={() => touch('command')} />)}
        {field('args', 'Arguments', <ChipInput values={d.args} onChange={(v) => set('args', v)} placeholder="Type an argument and press Enter" />)}
        {field('cwd', 'Starting directory', <input class="input mono" value={d.cwd} placeholder="Leave empty to use the home folder" spellcheck={false} onInput={(e) => set('cwd', (e.currentTarget as HTMLInputElement).value)} />)}
        <div class={`field${show('env') ? ' is-invalid' : ''}`}>
          <label>Environment variables</label>
          <div class="env-table">
            {d.env.map((r, i) => (
              <div class="env-row" key={i}>
                <input class="input mono" value={r.k} placeholder="NAME" spellcheck={false} aria-label="Variable name" onInput={(e) => setD((p) => ({ ...p, env: p.env.map((x, j) => (j === i ? { ...x, k: (e.currentTarget as HTMLInputElement).value } : x)) }))} onBlur={() => touch('env')} />
                <input class="input mono" value={r.v} placeholder="value" spellcheck={false} aria-label="Variable value" onInput={(e) => setD((p) => ({ ...p, env: p.env.map((x, j) => (j === i ? { ...x, v: (e.currentTarget as HTMLInputElement).value } : x)) }))} />
                <button type="button" class="icon-btn" aria-label="Remove variable" onClick={() => setD((p) => ({ ...p, env: p.env.filter((_, j) => j !== i) }))}><Icon name="x" size={13} /></button>
              </div>
            ))}
            <button type="button" class="btn-ghost is-sm" onClick={() => setD((p) => ({ ...p, env: [...p.env, { k: '', v: '' }] }))}><Icon name="plus" size={13} />Add variable</button>
          </div>
          {show('env') && <p class="field-error" role="alert"><Icon name="alertCircle" size={12} />{show('env')}</p>}
        </div>
        <div class="pe-row is-3">
          <div class="field"><label>Accent</label><Swatches value={d.accent} onChange={(v) => set('accent', v)} allowNone label="Accent color" /></div>
          <div class="field"><label>Theme</label>
            <select class="input" value={d.themeId} onChange={(e) => set('themeId', (e.currentTarget as HTMLSelectElement).value)}>
              <option value="">Default theme</option>
              {allThemes().map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
            </select>
          </div>
          {field('fontSize', 'Font size', <input class="input" inputMode="numeric" value={d.fontSize} placeholder="Global" spellcheck={false} onInput={(e) => set('fontSize', (e.currentTarget as HTMLInputElement).value.replace(/[^\d]/g, ''))} onBlur={() => touch('fontSize')} />)}
        </div>
        <div class={`pe-toggles${show('hidden') ? ' is-invalid' : ''}`}>
          <div class="toggle-row"><div><b>Show in new-tab menu</b><span>Hidden profiles stay available from Manage profiles.</span></div><Switch on={!d.hidden} onChange={(v) => set('hidden', !v)} label="Show in new-tab menu" /></div>
          <div class="toggle-row"><div><b>Use as default profile</b><span>Opened by Ctrl+Shift+T and when a session starts empty.</span></div><Switch on={d.makeDefault} disabled={!!existing && existing.id === defaultId} onChange={(v) => setD((p) => ({ ...p, makeDefault: v, hidden: v ? false : p.hidden }))} label="Use as default profile" /></div>
          {show('hidden') && <p class="field-error" role="alert"><Icon name="alertCircle" size={12} />{show('hidden')}</p>}
        </div>
      </div>
    </Modal>
  );
}
