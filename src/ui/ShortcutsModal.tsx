import { useState } from 'preact/hooks';
import { listCommands, type Command } from '../app/commands';
import { keycaps, shortcutsFor } from '../app/keybindings';
import { closeModal } from '../app/ui';
import { Icon } from './icons';
import { Modal } from './Modal';

const ORDER = ['Tabs', 'Panes', 'Terminal', 'Profiles', 'Session', 'View', 'App', 'Window'];
const NUMBERED = /^(tab\.goto|tab\.gotoAlt|profiles\.open)\.(\d)$/;

interface Row { id: string; title: string; keys: string[][] }

function buildRows(): Map<string, Row[]> {
  const groups = new Map<string, Row[]>();
  const add = (c: Command, title: string, shortcuts: string[]) => {
    const rows = groups.get(c.category) ?? [];
    rows.push({ id: c.id, title, keys: shortcuts.map(keycaps) });
    groups.set(c.category, rows);
  };
  for (const c of listCommands()) {
    const m = NUMBERED.exec(c.id);
    if (m) {
      if (m[2] !== '1') continue; // collapse "tab 1…9" families into one row
      if (m[1] === 'tab.goto') add(c, 'Go to tab 1…9 (9 = last)', ['Ctrl+Shift+1…9']);
      else if (m[1] === 'tab.gotoAlt') add(c, 'Go to tab 1…9 — enable with “Switch tabs with Alt+1…9”', ['Alt+1…9']);
      else add(c, 'New tab with the Nth profile (from the profile menu)', []);
      continue;
    }
    add(c, c.title, shortcutsFor(c));
  }
  return groups;
}

export function ShortcutsModal() {
  const [q, setQ] = useState('');
  const groups = buildRows();
  const needle = q.trim().toLowerCase();
  const cats = [...groups.keys()].sort((a, b) => (ORDER.indexOf(a) + 99) % 99 - (ORDER.indexOf(b) + 99) % 99);
  let shown = 0;
  return (
    <Modal title="Keyboard shortcuts" subtitle="Every action is a command. Esc closes." icon="keyboard" width={680} onClose={closeModal}>
      <label class="sc-search">
        <Icon name="search" size={15} />
        <input data-autofocus type="text" value={q} placeholder="Filter commands…" spellcheck={false} onInput={(e) => setQ((e.currentTarget as HTMLInputElement).value)}
          onKeyDown={(e) => { if (e.key === 'F1') { e.preventDefault(); closeModal(); } }} />
      </label>
      <div class="sc-list">
        {cats.map((cat) => {
          const rows = (groups.get(cat) ?? []).filter((r) => !needle || r.title.toLowerCase().includes(needle) || r.keys.some((k) => k.join('+').toLowerCase().includes(needle)));
          if (!rows.length) return null;
          shown += rows.length;
          return (
            <section key={cat} class="sc-group">
              <h3>{cat}</h3>
              {rows.map((r) => (
                <div key={r.id} class="sc-row">
                  <span class="sc-title">{r.title}</span>
                  <span class="sc-keys">
                    {r.keys.length === 0 && <span class="sc-none">—</span>}
                    {r.keys.map((combo, i) => (
                      <span key={i} class="sc-combo">
                        {i > 0 && <em>or</em>}
                        {combo.map((k) => <kbd key={k}>{k}</kbd>)}
                      </span>
                    ))}
                  </span>
                </div>
              ))}
            </section>
          );
        })}
        {shown === 0 && <div class="empty-state"><Icon name="search" size={22} /><p>No command matches “{q}”.</p></div>}
      </div>
    </Modal>
  );
}
