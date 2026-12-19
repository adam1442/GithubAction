import '../styles/palette.css';
import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import { activateTabById, newTab } from '../app/actions';
import { listCommands, runCommand } from '../app/commands';
import { keycaps, shortcutsFor } from '../app/keybindings';
import { profileOrDefault, visibleProfiles } from '../app/profiles';
import { updateSettings } from '../app/settings';
import { appStore } from '../app/store';
import { closeModal, openModal, type PaletteMode } from '../app/ui';
import { getBackend } from '../backend';
import { leaves } from '../layout/paneTree';
import { paneLabel } from '../layout/labels';
import { focusPane } from '../layout/workspace';
import { allThemes, previewTheme } from '../theme/themeStore';
import type { Theme } from '../theme/themes';
import { Icon } from './icons';
import { useStore } from './hooks';
import { Modal } from './Modal';
import { tabLabel } from './menus';

type Prefix = '>' | '@' | '#' | '%' | '?' | ':';

interface Item {
  key: string;
  title: string;
  category: string;
  keys: string[];
  icon?: string;
  theme?: Theme;
  hl?: number[];
  group?: string;
  /** Returns true to keep the palette open (help rows switch modes). */
  run(setRaw: (v: string) => void): boolean | void;
}

const MODES: Record<Prefix, { label: string; icon: string; placeholder: string; blurb: string }> = {
  '>': { label: 'Commands', icon: 'command', placeholder: 'Type a command…', blurb: 'Run any action' },
  '@': { label: 'Tabs & panes', icon: 'terminal', placeholder: 'Jump to a tab or pane…', blurb: 'Jump to a tab or pane' },
  '#': { label: 'Themes', icon: 'palette', placeholder: 'Search themes — arrows preview live…', blurb: 'Switch theme with live preview' },
  '%': { label: 'Profiles', icon: 'layers', placeholder: 'Open a profile in a new tab…', blurb: 'Open a profile in a new tab' },
  '?': { label: 'Help', icon: 'info', placeholder: 'Pick a mode…', blurb: 'Show this list' },
  ':': { label: 'Settings', icon: 'sliders', placeholder: 'Search settings…', blurb: 'Search every setting' },
};
const PREFIXES = Object.keys(MODES) as Prefix[];
const INITIAL: Record<PaletteMode, string> = { commands: '', themes: '#', tabs: '@', profiles: '%', settings: ':', help: '?' };

const boundary = (text: string, i: number): boolean => i === 0 || ' :-_./\\›'.includes(text[i - 1]) || (text[i - 1] === text[i - 1].toLowerCase() && text[i] !== text[i].toLowerCase());

/** Tiny scored fuzzy matcher: contiguous matches win, then word-start / consecutive subsequences. Returns matched indices for highlighting. */
export function fuzzy(q: string, text: string): { score: number; idx: number[] } | null {
  const needle = q.toLowerCase().replace(/\s+/g, ' ').trim();
  if (!needle) return { score: 0, idx: [] };
  const t = text.toLowerCase();
  const sub = t.indexOf(needle);
  if (sub >= 0) return { score: 200 - sub * 0.5 + (boundary(text, sub) ? 30 : 0) - t.length * 0.05, idx: Array.from({ length: needle.length }, (_, i) => sub + i) };
  const idx: number[] = [];
  let pos = 0;
  let prev = -2;
  let score = 0;
  for (const ch of needle) {
    if (ch === ' ') continue;
    let at = t.indexOf(ch, pos);
    if (at < 0) return null;
    if (!boundary(text, at)) {
      for (let j = at + 1; j < Math.min(t.length, at + 8); j++) if (t[j] === ch && boundary(text, j)) { at = j; break; }
    }
    idx.push(at);
    score += 10 + (at === prev + 1 ? 15 : 0) + (boundary(text, at) ? 12 : 0) - Math.min(8, (at - pos) * 0.6);
    prev = at;
    pos = at + 1;
  }
  return { score: score - t.length * 0.05, idx };
}

function Highlight({ text, idx }: { text: string; idx?: number[] }) {
  if (!idx?.length) return <>{text}</>;
  const on = new Set(idx);
  const out: ComponentChildren[] = [];
  let buf = '';
  let hot = false;
  const flush = (): void => { if (buf) out.push(hot ? <mark key={out.length}>{buf}</mark> : buf); buf = ''; };
  for (let i = 0; i < text.length; i++) {
    const h = on.has(i);
    if (h !== hot) { flush(); hot = h; }
    buf += text[i];
  }
  flush();
  return <>{out}</>;
}

// ---- recent commands (persisted through the storage adapter) ----
const RECENT_KEY = 'palette.recent';
let recent: string[] | null = null;
const recentLoad = getBackend().storage.load(RECENT_KEY).then((raw) => {
  try { const v: unknown = raw ? JSON.parse(raw) : []; recent = Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string').slice(0, 8) : []; } catch { recent = []; }
  return recent;
}).catch(() => { recent = []; return recent; });
function remember(id: string): void {
  recent = [id, ...(recent ?? []).filter((x) => x !== id)].slice(0, 8);
  void getBackend().storage.save(RECENT_KEY, JSON.stringify(recent)).catch(() => undefined);
}

function parse(raw: string): { mode: Prefix; q: string } {
  const c = raw[0] as Prefix | undefined;
  return c && PREFIXES.includes(c) ? { mode: c, q: raw.slice(1) } : { mode: '>', q: raw };
}

interface SettingRow { id: string; section: string; title: string; desc: string; sectionLabel: string }

export function CommandPalette({ mode = 'commands' }: { mode?: PaletteMode }) {
  const themeId = useStore(appStore, (s) => s.settings.themeId);
  const [raw, setRaw] = useState(INITIAL[mode]);
  const [idx, setIdx] = useState(0);
  const [recents, setRecents] = useState<string[]>(recent ?? []);
  const [rows, setRows] = useState<SettingRow[] | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const { mode: m, q } = parse(raw);

  useEffect(() => { void recentLoad.then((r) => setRecents(r)); }, []);
  useEffect(() => {
    if (m !== ':' || rows) return;
    void import('./settings/defs').then(({ buildDefs, SECTIONS }) => {
      const s = appStore.get();
      const defs = buildDefs({ s: s.settings, set: (p) => updateSettings(p), web: true, go: () => undefined, defaultProfileId: s.defaultProfileId });
      setRows(defs.map((d) => ({ id: d.id, section: d.section, title: d.title, desc: d.desc, sectionLabel: SECTIONS.find((x) => x.id === d.section)?.label ?? '' })));
    });
  }, [m]);

  const items = useMemo<Item[]>(() => {
    const base = ((): Item[] => {
      switch (m) {
        case '#': return allThemes().map((t) => ({ key: `theme:${t.id}`, title: t.name, category: t.type === 'light' ? 'Light theme' : 'Dark theme', keys: [], theme: t, run: () => updateSettings({ themeId: t.id }) }));
        case '%': return visibleProfiles().map((p) => ({ key: `profile:${p.id}`, title: p.name, category: 'Profile', icon: p.icon ?? 'terminal', keys: [], run: () => newTab(p.id) }));
        case '@': {
          const ws = appStore.get().workspace;
          const out: Item[] = [];
          ws.tabs.forEach((tab, ti) => {
            out.push({ key: `tab:${tab.id}`, title: tabLabel(tab), category: `Tab ${ti + 1}`, icon: 'terminal', keys: [], run: () => activateTabById(tab.id) });
            const ls = leaves(tab.root);
            if (ls.length > 1) ls.forEach((leaf, li) => out.push({
              key: `pane:${leaf.id}`, title: paneLabel(profileOrDefault(leaf.profileId).name, leaf.title), category: `Tab ${ti + 1} · pane ${li + 1}`, icon: 'columns', keys: [],
              run: () => { activateTabById(tab.id); appStore.set({ workspace: focusPane(appStore.get().workspace, tab.id, leaf.id) }); },
            }));
          });
          return out;
        }
        case '?': return PREFIXES.map((p) => ({ key: `help:${p}`, title: MODES[p].blurb, category: MODES[p].label, icon: MODES[p].icon, keys: [p], run: (set) => { set(p === '>' ? '' : p); return true; } }));
        case ':': return (rows ?? []).map((r) => ({ key: `set:${r.id}`, title: r.title, category: r.sectionLabel, icon: 'sliders', keys: [], run: () => openModal({ kind: 'settings', section: r.section }) }));
        default: {
          const cmds = listCommands().filter((c) => !c.hidden && (!c.when || c.when()));
          const rank = new Map(recents.map((id, i) => [id, i]));
          // themes are reachable from the default mode while searching ("nord" → Theme: Nord, previewed live)
          const themeRows: Item[] = q.trim() ? allThemes().map((t) => ({ key: `theme:${t.id}`, title: `Theme: ${t.name}`, category: 'Appearance', keys: [], theme: t, icon: 'palette', run: () => updateSettings({ themeId: t.id }) })) : [];
          return cmds.map((c): Item => ({
            key: c.id, title: c.title, category: c.category, keys: shortcutsFor(c).slice(0, 1), icon: 'command',
            group: rank.has(c.id) ? 'Recent' : c.category,
            run: () => { remember(c.id); void runCommand(c.id); },
          })).sort((a, b) => {
            const ra = rank.get(a.key) ?? 99;
            const rb = rank.get(b.key) ?? 99;
            return ra - rb || 0;
          }).concat(themeRows);
        }
      }
    })();
    const needle = q.trim();
    if (!needle) return base.slice(0, 120);
    const scored: { it: Item; sc: number }[] = [];
    for (const it of base) {
      const a = fuzzy(needle, it.title);
      const lead = `${it.category} `;
      const b = fuzzy(needle, lead + it.title);
      let best: { sc: number; hl: number[] } | null = a ? { sc: a.score, hl: a.idx } : null;
      if (b && (!best || b.score - 6 > best.sc)) best = { sc: b.score - 6, hl: b.idx.filter((i) => i >= lead.length).map((i) => i - lead.length) };
      if (best) scored.push({ it: { ...it, hl: best.hl }, sc: best.sc + (recents.includes(it.key) ? 8 : 0) });
    }
    return scored.sort((x, y) => y.sc - x.sc).slice(0, 80).map((x) => x.it);
  }, [raw, rows, recents]);

  useEffect(() => { if (m === '#' && !q) setIdx(Math.max(0, items.findIndex((i) => i.theme?.id === themeId))); }, []);
  useEffect(() => { if (idx >= items.length) setIdx(Math.max(0, items.length - 1)); }, [items.length]);
  // live theme preview follows the highlighted row; leaving restores the committed theme
  useEffect(() => { previewTheme(items[idx]?.theme ?? null); }, [idx, items]);
  useEffect(() => () => previewTheme(null), []);
  useEffect(() => { list.current?.querySelector<HTMLElement>('.pal-item.is-on')?.scrollIntoView({ block: 'nearest' }); }, [idx, items]);

  const run = (it: Item | undefined): void => {
    if (!it) return;
    previewTheme(null);
    const keep = it.run((v) => { setRaw(v); setIdx(0); });
    if (keep) return;
    closeModal();
  };
  const info = MODES[m];
  let lastGroup = '';

  return (
    <Modal bare title="Command palette" width="min(660px, 92vw)" className="is-palette" onClose={closeModal}>
      <div class="pal" onKeyDown={(e) => {
        if (e.key === 'ArrowDown') { e.preventDefault(); setIdx((i) => Math.min(items.length - 1, i + 1)); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); setIdx((i) => Math.max(0, i - 1)); }
        else if (e.key === 'PageDown') { e.preventDefault(); setIdx((i) => Math.min(items.length - 1, i + 8)); }
        else if (e.key === 'PageUp') { e.preventDefault(); setIdx((i) => Math.max(0, i - 8)); }
        else if (e.key === 'Home' && e.ctrlKey) { e.preventDefault(); setIdx(0); }
        else if (e.key === 'Enter') { e.preventDefault(); run(items[idx]); }
      }}>
        <label class="pal-input">
          <Icon name={info.icon} size={16} />
          <input data-autofocus value={raw} placeholder={info.placeholder} spellcheck={false} aria-label="Command palette" autocomplete="off"
            onInput={(e) => { setRaw((e.currentTarget as HTMLInputElement).value); setIdx(0); }} />
          {m !== '>' && <span class="pal-mode">{info.label}</span>}
          <kbd>Esc</kbd>
        </label>
        <div class="pal-list" ref={list} role="listbox">
          {items.map((it, i) => {
            const head = !q.trim() && it.group && it.group !== lastGroup ? it.group : null;
            if (it.group) lastGroup = it.group;
            return (
              <>
                {head && <div class="pal-group" key={`g:${head}`}>{head}</div>}
                <div key={it.key} role="option" aria-selected={i === idx} class={`pal-item ${i === idx ? 'is-on' : ''}`} onPointerMove={() => { if (i !== idx) setIdx(i); }} onClick={() => run(it)}>
                  {it.theme
                    ? <span class="pal-dots">{[1, 2, 3, 4, 5, 6].map((n) => <i key={n} style={`background:${it.theme!.terminal.ansi[n]}`} />)}</span>
                    : <span class="pal-ico"><Icon name={it.icon ?? 'command'} size={14} /></span>}
                  <span class="pal-title"><Highlight text={it.title} idx={it.hl} /></span>
                  {it.theme?.id === themeId && <span class="badge is-accent">Active</span>}
                  <span class="pal-cat">{it.category}</span>
                  {it.keys.map((k) => <span class="k-keys" key={k}>{keycaps(k).map((x, n) => <kbd key={n}>{x}</kbd>)}</span>)}
                </div>
              </>
            );
          })}
          {!items.length && <div class="empty-state"><Icon name="search" size={20} /><p>{m === ':' && !rows ? 'Loading settings…' : `Nothing matches “${q}”.`}</p></div>}
        </div>
        <footer class="pal-foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> navigate</span><span><kbd>↵</kbd> run</span>
          <span class="pal-modes">{PREFIXES.map((p) => <button type="button" key={p} class={`pal-prefix ${p === m ? 'is-on' : ''}`} data-tip={MODES[p].blurb} tabIndex={-1} onClick={() => { setRaw(p === '>' ? '' : p); setIdx(0); }}><kbd>{p}</kbd></button>)}</span>
        </footer>
      </div>
    </Modal>
  );
}
