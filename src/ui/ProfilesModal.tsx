import { useRef, useState } from 'preact/hooks';
import { appStore } from '../app/store';
import { closeModal, openModal } from '../app/ui';
import { deleteProfile, duplicateProfile, reorderProfiles, saveProfile, setDefaultProfile } from '../app/profiles';
import { toast } from './Toasts';
import { Icon } from './icons';
import { useStore } from './hooks';
import { Modal } from './Modal';
import { beginReorder } from './reorder';

export function ProfilesModal() {
  const profiles = useStore(appStore, (s) => s.profiles);
  const defaultId = useStore(appStore, (s) => s.defaultProfileId);
  const [confirm, setConfirm] = useState<string | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const visibleCount = profiles.filter((p) => !p.hidden).length;

  const edit = (id: string | null) => openModal({ kind: 'profileEditor', profileId: id, back: true });
  const startDrag = (e: PointerEvent, index: number) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const els = Array.from(list.current?.querySelectorAll<HTMLElement>('.pm-row') ?? []);
    beginReorder({ event: e, els, index, axis: 'y', gap: 6, onCommit: reorderProfiles });
  };

  return (
    <Modal
      title="Profiles" subtitle="Detected shells and your own. Drag to reorder the new-tab menu." icon="sliders" width={640} onClose={closeModal}
      footer={
        <>
          <span class="foot-hint">{profiles.length} profiles · {visibleCount} shown in the menu</span>
          <button type="button" class="btn-ghost" onClick={closeModal}>Done</button>
          <button type="button" class="btn-primary is-sm" onClick={() => edit(null)}><Icon name="plus" size={14} stroke={2} />New profile</button>
        </>
      }
    >
      <div class="pm-list" ref={list}>
        {profiles.map((p, i) => (
          <div key={p.id} class={`pm-row${p.hidden ? ' is-hidden' : ''}`}>
            <button type="button" class="pm-grip" aria-label={`Reorder ${p.name}`} tabIndex={-1} onPointerDown={(e) => startDrag(e, i)}><Icon name="gripV" size={16} /></button>
            <span class="pm-ico" style={`--c:${p.color ?? 'var(--accent-2)'}`}><Icon name={p.icon ?? 'terminal'} size={16} /></span>
            <div class="pm-meta">
              <b>{p.name}</b>
              <span>{p.command || '—'}</span>
            </div>
            <div class="pm-badges">
              {p.id === defaultId && <span class="badge is-accent">Default</span>}
              <span class="badge">{p.detected ? 'Detected' : 'Custom'}</span>
              {p.hidden && <span class="badge">Hidden</span>}
            </div>
            <div class="pm-actions">
              <button type="button" class="icon-btn" data-tip={p.id === defaultId ? 'Default profile' : 'Set as default'} aria-label="Set as default" disabled={p.id === defaultId} onClick={() => { setDefaultProfile(p.id); if (p.hidden) saveProfile({ ...p, hidden: false }); }}><Icon name="star" size={14} /></button>
              <button type="button" class="icon-btn" data-tip={p.hidden ? 'Show in menu' : 'Hide from menu'} aria-label={p.hidden ? 'Show in menu' : 'Hide from menu'}
                onClick={() => { if (!p.hidden && (visibleCount < 2 || p.id === defaultId)) { toast(p.id === defaultId ? 'The default profile cannot be hidden' : 'At least one profile must stay visible', 'warn'); return; } saveProfile({ ...p, hidden: !p.hidden }); }}>
                <Icon name={p.hidden ? 'eyeOff' : 'eye'} size={14} />
              </button>
              <button type="button" class="icon-btn" data-tip="Duplicate" aria-label="Duplicate" onClick={() => { const c = duplicateProfile(p.id); if (c) toast(`Created “${c.name}”`, 'success', { duration: 1600 }); }}><Icon name="copy" size={14} /></button>
              <button type="button" class="icon-btn" data-tip="Edit" aria-label={`Edit ${p.name}`} onClick={() => edit(p.id)}><Icon name="pencil" size={14} /></button>
              {!p.detected && (
                <button
                  type="button" class={`icon-btn is-danger${confirm === p.id ? ' is-armed' : ''}`} data-tip={confirm === p.id ? 'Click again to delete' : 'Delete'} aria-label={`Delete ${p.name}`}
                  onBlur={() => setConfirm((c) => (c === p.id ? null : c))}
                  onClick={() => { if (confirm === p.id) { deleteProfile(p.id); setConfirm(null); } else setConfirm(p.id); }}
                ><Icon name="trash" size={14} /></button>
              )}
            </div>
          </div>
        ))}
      </div>
    </Modal>
  );
}
