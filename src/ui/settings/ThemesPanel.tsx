import { useEffect, useState } from 'preact/hooks';
import { appStore } from '../../app/store';
import { updateSettings } from '../../app/settings';
import { contrast } from '../../theme/color';
import { allThemes, previewTheme } from '../../theme/themeStore';
import { ANSI_NAMES, deriveUi, themes as builtIn, type Theme } from '../../theme/themes';
import { exportWindowsTerminalScheme, parseWindowsTerminalScheme } from '../../theme/wtScheme';
import { toast } from '../Toasts';
import { Icon } from '../icons';
import { useStore } from '../hooks';
import { ColorField } from './ColorPicker';
import { Segmented } from './controls';
import { copyText, downloadText, pickTextFile } from './files';
import { pickTheme, ThemeGrid } from './ThemePicker';

const newId = (): string => `custom-${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;

function save(list: Theme[]): void { updateSettings({ customThemes: list }); }

/** Rebuilds chrome tokens after a palette edit so UI + terminal stay consistent. */
const withUi = (t: Theme): Theme => ({ ...t, ui: deriveUi(t.type, t.terminal, t.accent) });

function Editor({ theme, onChange }: { theme: Theme; onChange(t: Theme): void }) {
  const tc = theme.terminal;
  const setT = (patch: Partial<Theme['terminal']>): void => onChange(withUi({ ...theme, terminal: { ...tc, ...patch } }));
  const setAnsi = (i: number, v: string): void => setT({ ansi: tc.ansi.map((c, k) => (k === i ? v : c)) });
  const ratio = contrast(tc.foreground, tc.background);
  const core: { k: 'background' | 'foreground' | 'cursor' | 'cursorAccent' | 'selectionBackground'; label: string; alpha?: boolean }[] = [
    { k: 'background', label: 'Background' }, { k: 'foreground', label: 'Text' }, { k: 'cursor', label: 'Cursor' },
    { k: 'cursorAccent', label: 'Cursor text' }, { k: 'selectionBackground', label: 'Selection', alpha: true },
  ];
  return (
    <div class="ted">
      <div class="ted-head">
        <input class="input ted-name" value={theme.name} aria-label="Theme name" maxLength={60} onInput={(e) => onChange({ ...theme, name: (e.currentTarget as HTMLInputElement).value })} />
        <Segmented label="Theme type" value={theme.type} options={[{ value: 'dark', label: 'Dark' }, { value: 'light', label: 'Light' }]} onChange={(type) => onChange(withUi({ ...theme, type }))} />
        <span class={`ted-contrast ${ratio >= 7 ? 'is-good' : ratio >= 4.5 ? 'is-ok' : 'is-bad'}`} data-tip="Text vs background contrast">{ratio.toFixed(1)}:1 <Icon name={ratio >= 4.5 ? 'check' : 'alertTriangle'} size={12} stroke={2} /></span>
      </div>
      <div class="ted-grid">
        {core.map((c) => (
          <label key={c.k} class="ted-item"><span>{c.label}</span>
            <ColorField label={c.label} value={tc[c.k]} allowAlpha={c.alpha} onChange={(v) => setT({ [c.k]: v })} />
          </label>
        ))}
        {(['from', 'via', 'to'] as const).map((k) => (
          <label key={k} class="ted-item"><span>Accent {k}</span>
            <ColorField label={`Accent ${k}`} value={theme.accent[k] ?? theme.accent.from} onChange={(v) => onChange(withUi({ ...theme, accent: { ...theme.accent, [k]: v } }))} />
          </label>
        ))}
      </div>
      <h5 class="ted-sub">ANSI palette</h5>
      <div class="ted-ansi">
        {tc.ansi.map((c, i) => (
          <span key={i} class="ted-ansi-cell" data-tip={ANSI_NAMES[i]}>
            <ColorField class="is-compact" label={ANSI_NAMES[i]} value={c} onChange={(v) => setAnsi(i, v)} />
          </span>
        ))}
      </div>
    </div>
  );
}

export function ThemesPanel() {
  const s = useStore(appStore, (st) => st.settings);
  const [filter, setFilter] = useState<'all' | 'dark' | 'light'>('all');
  const [editing, setEditing] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [importText, setImportText] = useState('');
  const [importError, setImportError] = useState('');
  const [armed, setArmed] = useState(false);

  const list = allThemes().filter((t) => filter === 'all' || t.type === filter);
  const current = allThemes().find((t) => t.id === s.themeId) ?? builtIn[0];
  const editingTheme = s.customThemes.find((t) => t.id === editing);

  // while editing a theme that is not active, show it live; always revert on leave
  useEffect(() => {
    if (editingTheme && editingTheme.id !== s.themeId) previewTheme(editingTheme);
    return () => previewTheme(null);
  }, [editingTheme, s.themeId]);
  useEffect(() => setArmed(false), [s.themeId]);

  const add = (t: Theme): void => { updateSettings({ customThemes: [...s.customThemes, t], themeId: t.id }); setEditing(t.id); };
  const duplicate = (): void => add(withUi({ ...current, id: newId(), name: `${current.name} copy`, custom: true }));
  const remove = (): void => {
    if (!armed) { setArmed(true); return; }
    updateSettings({ customThemes: s.customThemes.filter((t) => t.id !== current.id), themeId: builtIn[0].id });
    setEditing(null);
    setArmed(false);
    toast(`Deleted “${current.name}”`, 'info', { duration: 1800 });
  };
  const doImport = (text: string): void => {
    const res = parseWindowsTerminalScheme(text);
    if ('error' in res) { setImportError(res.error); return; }
    add(res.theme);
    setImporting(false);
    setImportText('');
    setImportError('');
    toast(`Imported “${res.theme.name}”`, 'success', { duration: 2000 });
  };

  return (
    <div class="themes-panel">
      <div class="tp-bar">
        <Segmented<'all' | 'dark' | 'light'> label="Filter themes" value={filter} onChange={setFilter} options={[{ value: 'all', label: `All ${allThemes().length}` }, { value: 'dark', label: 'Dark' }, { value: 'light', label: 'Light' }]} />
        <span class="foot-spacer" />
        <button type="button" class="btn-ghost is-sm" onClick={() => setImporting(!importing)}><Icon name="upload" size={14} /> Import Windows Terminal scheme</button>
      </div>

      {importing && (
        <div class="tp-import">
          <textarea class="input mono" rows={6} spellcheck={false} placeholder={'Paste a Windows Terminal colour scheme:\n{ "name": "My scheme", "background": "#0c0c0c", … }'} value={importText}
            onInput={(e) => { setImportText((e.currentTarget as HTMLTextAreaElement).value); setImportError(''); }} />
          {importError && <p class="field-error">{importError}</p>}
          <div class="tp-import-actions">
            <button type="button" class="btn-ghost is-sm" onClick={async () => { const t = await pickTextFile('.json,application/json'); if (t) doImport(t); }}><Icon name="folder" size={14} /> Choose file…</button>
            <span class="foot-spacer" />
            <button type="button" class="btn-primary is-sm" disabled={!importText.trim()} onClick={() => doImport(importText)}>Import</button>
          </div>
        </div>
      )}

      <ThemeGrid themes={list} selectedId={s.themeId} onPick={pickTheme} />

      <div class="tp-selected">
        <div class="tp-selected-name"><span class="tp-dot" style={`background:var(--accent-gradient)`} /> <b>{current.name}</b> <em>{current.custom ? 'Custom theme' : `Built-in · ${current.type}`}</em></div>
        <span class="foot-spacer" />
        <button type="button" class="btn-ghost is-sm" onClick={duplicate}><Icon name="copy" size={14} /> {current.custom ? 'Duplicate' : 'Duplicate to edit'}</button>
        <button type="button" class="btn-ghost is-sm" onClick={() => { downloadText(`${current.name}.json`, exportWindowsTerminalScheme(current)); }}><Icon name="download" size={14} /> Export</button>
        <button type="button" class="btn-ghost is-sm" onClick={() => void copyText(exportWindowsTerminalScheme(current)).then(() => toast('Scheme JSON copied', 'success', { duration: 1400 }))}><Icon name="clipboard" size={14} /> Copy JSON</button>
        {current.custom && (
          <>
            <button type="button" class={`btn-ghost is-sm ${editing === current.id ? 'is-armed' : ''}`} onClick={() => setEditing(editing === current.id ? null : current.id)}><Icon name="pencil" size={14} /> {editing === current.id ? 'Done' : 'Edit colours'}</button>
            <button type="button" class={`btn-ghost is-sm is-danger ${armed ? 'is-armed' : ''}`} onClick={remove} onBlur={() => setArmed(false)}><Icon name="trash" size={14} /> {armed ? 'Click to confirm' : 'Delete'}</button>
          </>
        )}
      </div>

      {editingTheme && <Editor theme={editingTheme} onChange={(t) => save(s.customThemes.map((x) => (x.id === t.id ? t : x)))} />}
    </div>
  );
}
