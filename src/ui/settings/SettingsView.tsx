import { useEffect, useMemo, useState } from 'preact/hooks';
import { closeModal, openModal } from '../../app/ui';
import { updateSettings } from '../../app/settings';
import { appStore } from '../../app/store';
import { Icon } from '../icons';
import { useStore } from '../hooks';
import { Modal } from '../Modal';
import { AboutPanel } from './AboutPanel';
import { AdvancedPanel } from './AdvancedPanel';
import { Row } from './controls';
import { buildDefs, SECTIONS, type SectionId } from './defs';
import { KeybindingsPanel } from './KeybindingsPanel';
import { closeTopPopover } from './Popover';
import { ThemesPanel } from './ThemesPanel';

function ProfilesPanel() {
  const profiles = useStore(appStore, (s) => s.profiles);
  const def = useStore(appStore, (s) => s.defaultProfileId);
  return (
    <div class="prof-panel">
      <div class="prof-list">
        {profiles.map((p) => (
          <div key={p.id} class={`prof-row ${p.hidden ? 'is-hidden' : ''}`}>
            <span class="prof-ico" style={`--c:${p.color ?? 'var(--accent)'}`}><Icon name={p.icon ?? 'terminal'} size={16} /></span>
            <span class="prof-name"><b>{p.name}</b></span>
            {p.id === def && <span class="badge is-accent">Default</span>}
            {p.hidden && <span class="badge">Hidden</span>}
            <button type="button" class="icon-btn" aria-label={`Edit ${p.name}`} onClick={() => openModal({ kind: 'profileEditor', profileId: p.id, back: true })}><Icon name="pencil" size={14} /></button>
          </div>
        ))}
      </div>
      <div class="prof-actions">
        <button type="button" class="btn-ghost is-sm" onClick={() => openModal({ kind: 'profileEditor', profileId: null, back: true })}><Icon name="plus" size={14} /> New profile</button>
        <button type="button" class="btn-primary is-sm" onClick={() => openModal({ kind: 'profiles' })}><Icon name="layers" size={14} /> Manage profiles…</button>
      </div>
    </div>
  );
}

export function SettingsView({ section: initial }: { section?: string }) {
  const s = useStore(appStore, (st) => st.settings);
  const kind = useStore(appStore, (st) => st.backendKind);
  const defaultProfileId = useStore(appStore, (st) => st.defaultProfileId);
  useStore(appStore, (st) => st.profiles);
  const [section, setSection] = useState<SectionId>(SECTIONS.some((x) => x.id === initial) ? (initial as SectionId) : 'general');
  const [q, setQ] = useState('');

  useEffect(() => { if (initial && SECTIONS.some((x) => x.id === initial)) setSection(initial as SectionId); }, [initial]);

  const defs = buildDefs({ s, set: updateSettings, web: kind === 'mock', go: (id) => { setQ(''); setSection(id); }, defaultProfileId });
  const words = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const hit = (text: string): boolean => words.every((w) => text.toLowerCase().includes(w));
  const matches = useMemo(() => (words.length ? defs.filter((d) => hit(`${d.title} ${d.desc} ${d.keywords ?? ''} ${SECTIONS.find((x) => x.id === d.section)?.label}`)) : []), [q, s, defaultProfileId, kind]);
  const specials = words.length ? SECTIONS.filter((x) => x.special && hit(`${x.label} ${x.keywords} ${x.blurb}`)) : [];
  const counts = (id: SectionId): number => matches.filter((m) => m.section === id).length + (specials.some((x) => x.id === id) ? 1 : 0);
  const cur = SECTIONS.find((x) => x.id === section)!;
  const searching = words.length > 0;
  const needle = q.trim();

  const renderRow = (d: ReturnType<typeof buildDefs>[number]) => (
    <Row key={d.id} id={d.id} title={d.title} desc={d.desc} wide={d.wide} disabled={d.disabled} note={d.note} query={needle}>{d.render()}</Row>
  );

  let body;
  if (searching) {
    const groups = SECTIONS.filter((x) => matches.some((m) => m.section === x.id));
    body = (
      <>
        {specials.length > 0 && (
          <div class="set-jumps">
            {specials.map((x) => <button key={x.id} type="button" class="set-jump" onClick={() => { setQ(''); setSection(x.id); }}><Icon name={x.icon} size={16} /><span><b>{x.label}</b><small>{x.blurb}</small></span><Icon name="arrowRight" size={14} /></button>)}
          </div>
        )}
        {groups.map((g) => (
          <section key={g.id} class="set-group">
            <h3 class="set-group-title"><Icon name={g.icon} size={14} /> {g.label}</h3>
            {matches.filter((m) => m.section === g.id).map(renderRow)}
          </section>
        ))}
        {!groups.length && !specials.length && <div class="empty-state set-empty"><Icon name="search" size={22} /><p>No settings match “{needle}”.</p></div>}
      </>
    );
  } else if (section === 'themes') body = <ThemesPanel />;
  else if (section === 'profiles') body = <ProfilesPanel />;
  else if (section === 'keybindings') body = <KeybindingsPanel />;
  else if (section === 'advanced') body = <AdvancedPanel />;
  else if (section === 'about') body = <AboutPanel />;
  else body = <section class="set-group">{defs.filter((d) => d.section === section).map(renderRow)}</section>;

  return (
    <Modal bare title="Settings" width="min(1120px, 94vw)" className="is-settings" onClose={() => { if (closeTopPopover()) return; if (q) { setQ(''); return; } closeModal(); }}>
      <aside class="set-side">
        <label class="set-search">
          <Icon name="search" size={15} />
          <input data-autofocus value={q} placeholder="Search settings" spellcheck={false} aria-label="Search settings" onInput={(e) => setQ((e.currentTarget as HTMLInputElement).value)} />
          {q && <button type="button" class="icon-btn" aria-label="Clear search" onClick={() => setQ('')}><Icon name="x" size={13} /></button>}
        </label>
        <nav class="set-nav" aria-label="Settings sections">
          {SECTIONS.map((x) => {
            const n = searching ? counts(x.id) : 0;
            return (
              <button key={x.id} type="button" class={`set-nav-item ${!searching && x.id === section ? 'is-on' : ''} ${searching && !n ? 'is-dim' : ''}`} aria-current={!searching && x.id === section ? 'page' : undefined}
                onClick={() => { setQ(''); setSection(x.id); }}>
                <Icon name={x.icon} size={16} />
                <span>{x.label}</span>
                {searching && n > 0 && <em>{n}</em>}
              </button>
            );
          })}
        </nav>
        <p class="set-foot">Changes apply instantly and are saved automatically.</p>
      </aside>
      <section class="set-main" aria-live="polite">
        <header class="set-head">
          <div>
            <h2>{searching ? 'Search results' : cur.label}</h2>
            <p>{searching ? `${matches.length + specials.length} match${matches.length + specials.length === 1 ? '' : 'es'}` : cur.blurb}</p>
          </div>
          <button type="button" class="icon-btn" aria-label="Close settings" onClick={closeModal}><Icon name="x" size={16} /></button>
        </header>
        <div class="set-scroll" key={searching ? 'search' : section}>{body}</div>
      </section>
    </Modal>
  );
}
