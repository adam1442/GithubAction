import { useEffect, useMemo, useState } from 'preact/hooks';
import { listCommands, type Command } from '../../app/commands';
import { keycaps, parseShortcut, shortcutsFor } from '../../app/keybindings';
import { updateSettings } from '../../app/settings';
import { appStore } from '../../app/store';
import { Icon } from '../icons';
import { useStore } from '../hooks';

/** Canonical form for conflict detection ('+' and '=' are the same physical key). */
function canon(s: string): string {
  const c = parseShortcut(s);
  const key = c.key === '+' ? '=' : c.key;
  return `${c.ctrl ? 'C' : ''}${c.alt ? 'A' : ''}${key !== '=' && c.shift ? 'S' : ''}${c.meta ? 'M' : ''}:${key}`;
}

const CODE_KEYS: Record<string, string> = { Minus: 'Minus', Equal: '=', Comma: ',', Period: '.', Slash: '/', Backslash: '\\', Semicolon: ';', Quote: "'", BracketLeft: '[', BracketRight: ']', Backquote: '`' };

/** KeyboardEvent → shortcut string in the registry's format (e.g. `Ctrl+Shift+P`). */
export function eventToShortcut(e: KeyboardEvent): string | null {
  if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return null;
  let key: string;
  if (e.code.startsWith('Key')) key = e.code.slice(3);
  else if (e.code.startsWith('Digit')) key = e.code.slice(5);
  else if (CODE_KEYS[e.code]) key = CODE_KEYS[e.code];
  else if (e.key === ' ') key = 'Space';
  else key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Meta'].filter(Boolean) as string[];
  return [...mods, key].join('+');
}

interface Pending { id: string; combo: string; other: Command }

export function KeybindingsPanel() {
  const kb = useStore(appStore, (s) => s.settings.keybindings);
  const [q, setQ] = useState('');
  const [rec, setRec] = useState<string | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const cmds = useMemo(() => listCommands().sort((a, b) => a.category.localeCompare(b.category) || a.title.localeCompare(b.title)), []);

  const setBinding = (id: string, list: string[] | null): void => {
    const next = { ...appStore.get().settings.keybindings };
    const def = cmds.find((c) => c.id === id)?.shortcuts ?? [];
    if (list === null || (list.length === def.length && list.every((x, i) => x === def[i]))) delete next[id]; else next[id] = list;
    updateSettings({ keybindings: next });
  };

  useEffect(() => {
    if (!rec) return;
    const onKey = (e: KeyboardEvent): void => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') { setRec(null); return; }
      const mod = e.ctrlKey || e.altKey || e.metaKey || e.shiftKey;
      if ((e.key === 'Backspace' || e.key === 'Delete') && !mod) { setBinding(rec, []); setRec(null); return; }
      const combo = eventToShortcut(e);
      if (!combo) return;
      const other = cmds.find((c) => c.id !== rec && shortcutsFor(c).some((s) => canon(s) === canon(combo)));
      if (other) { setPending({ id: rec, combo, other }); setRec(null); return; }
      setBinding(rec, [combo]);
      setRec(null);
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [rec]);

  const needle = q.trim().toLowerCase();
  const rows = cmds.filter((c) => !needle || `${c.title} ${c.category} ${c.id} ${shortcutsFor(c).join(' ')}`.toLowerCase().includes(needle));
  const overrides = Object.keys(kb).length;
  let last = '';

  return (
    <div class="kb-panel">
      <div class="kb-bar">
        <label class="sc-search"><Icon name="search" size={14} /><input value={q} placeholder="Filter commands or shortcuts" spellcheck={false} aria-label="Filter commands" onInput={(e) => setQ((e.currentTarget as HTMLInputElement).value)} /></label>
        <button type="button" class="btn-ghost is-sm" disabled={!overrides} onClick={() => updateSettings({ keybindings: {} })}><Icon name="rotateCcw" size={14} /> Reset all{overrides ? ` (${overrides})` : ''}</button>
      </div>
      {pending && (
        <div class="kb-conflict" role="alert">
          <Icon name="alertTriangle" size={16} />
          <p><b>{pending.combo.split('+').join(' + ')}</b> is already used by <b>{pending.other.title}</b>.</p>
          <button type="button" class="btn-ghost is-sm" onClick={() => setPending(null)}>Keep both off</button>
          <button type="button" class="btn-primary is-sm" onClick={() => { setBinding(pending.other.id, shortcutsFor(pending.other).filter((s) => canon(s) !== canon(pending.combo))); setBinding(pending.id, [pending.combo]); setPending(null); }}>Replace</button>
        </div>
      )}
      <div class="kb-list">
        {rows.map((c) => {
          const keys = shortcutsFor(c);
          const head = c.category !== last ? ((last = c.category), <h3 class="kb-group" key={`h-${c.category}`}>{c.category}</h3>) : null;
          const changed = c.id in kb;
          return (
            <>
              {head}
              <div class={`kb-row ${rec === c.id ? 'is-rec' : ''}`} key={c.id}>
                <span class="kb-title">{c.title}</span>
                <button type="button" class="kb-keys" aria-label={`Change shortcut for ${c.title}`} onClick={() => { setPending(null); setRec(rec === c.id ? null : c.id); }}>
                  {rec === c.id ? <span class="kb-rec">Press a shortcut… <small>Esc cancels · ⌫ clears</small></span>
                    : keys.length ? keys.map((k) => <span class="k-keys" key={k}>{keycaps(k).map((x, i) => <kbd key={i}>{x}</kbd>)}</span>) : <span class="kb-none">Not set</span>}
                </button>
                <button type="button" class="icon-btn" aria-label={`Reset ${c.title}`} data-tip="Reset to default" disabled={!changed} onClick={() => setBinding(c.id, null)}><Icon name="rotateCcw" size={14} /></button>
              </div>
            </>
          );
        })}
        {!rows.length && <div class="empty-state"><p>No command matches “{q}”.</p></div>}
      </div>
    </div>
  );
}
