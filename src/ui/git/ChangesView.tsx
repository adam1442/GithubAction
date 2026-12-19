import { useEffect, useRef, useState } from 'preact/hooks';
import type { GitFileChange, GitStatus } from '../../backend/types';
import { appStore } from '../../app/store';
import { commitChanges, copyText, stagePaths, typeInTerminal, unstagePaths } from '../../git/gitActions';
import { gitService } from '../../git/gitService';
import { gitUi, openDiff } from '../../git/gitUi';
import { useStore } from '../hooks';
import { Icon } from '../icons';
import { splitPath, STATUS_LETTER } from './gitFmt';

type SectionId = 'conflicts' | 'staged' | 'changes' | 'untracked';

function FileRow({ f, section, cwd }: { f: GitFileChange; section: SectionId; cwd: string }) {
  const { name, dir } = splitPath(f.path);
  const staged = section === 'staged';
  const open = () => openDiff({ cwd, path: f.path, staged, untracked: f.kind === 'untracked' });
  return (
    <div class="gf" role="listitem">
      <button class="gf-main" onClick={open} title={f.path}>
        <span class={`gf-badge k-${f.kind}`} aria-label={f.kind}>{STATUS_LETTER[f.kind] ?? 'M'}</span>
        <span class="gf-name">{name}</span>
        <span class="gf-dir">{dir}</span>
      </button>
      <span class="gf-actions">
        <button class="gf-act" aria-label="Open diff" data-tip="Open diff" onClick={open}><Icon name="gEye" size={13} /></button>
        <button class="gf-act" aria-label="Copy path" data-tip="Copy path" onClick={() => { void copyText(f.path, 'path'); }}><Icon name="copy" size={13} /></button>
        {staged
          ? <button class="gf-act" aria-label="Unstage" data-tip="Unstage" onClick={() => { void unstagePaths(cwd, [f.path]); }}><Icon name="gMinus" size={14} /></button>
          : <button class="gf-act" aria-label={section === 'conflicts' ? 'Mark resolved' : 'Stage'} data-tip={section === 'conflicts' ? 'Mark resolved (stage)' : 'Stage'} onClick={() => { void stagePaths(cwd, [f.path]); }}><Icon name="plus" size={14} /></button>}
      </span>
    </div>
  );
}

function Section({ id, title, files, cwd, tone }: { id: SectionId; title: string; files: GitFileChange[]; cwd: string; tone?: string }) {
  const [closed, setClosed] = useState(false);
  if (!files.length) return null;
  const staged = id === 'staged';
  const bulk = () => { void (staged ? unstagePaths(cwd, files.map((f) => f.path)) : stagePaths(cwd, files.map((f) => f.path))); };
  return (
    <section class={`gs${tone ? ' is-' + tone : ''}`}>
      <header class="gs-head">
        <button class="gs-toggle" aria-expanded={!closed} onClick={() => setClosed(!closed)}>
          <Icon name={closed ? 'chevronRight' : 'chevronDown'} size={13} />
          <span class="gs-title">{title}</span>
          <span class="gs-count">{files.length}</span>
        </button>
        <button class="gf-act gs-bulk" aria-label={staged ? 'Unstage all' : id === 'conflicts' ? 'Mark all resolved' : 'Stage all'} data-tip={staged ? 'Unstage all' : id === 'conflicts' ? 'Mark all resolved' : 'Stage all'} onClick={bulk}>
          <Icon name={staged ? 'gMinus' : 'plus'} size={14} />
        </button>
      </header>
      {!closed && <div class="gs-list" role="list">{files.map((f) => <FileRow key={f.path + (f.kind === 'untracked' ? '?' : '')} f={f} section={id} cwd={cwd} />)}</div>}
    </section>
  );
}

function Gauge({ message }: { message: string }) {
  const lines = message.split('\n');
  const subject = [...lines[0]].length;
  const longBody = lines.findIndex((l, i) => i > 0 && l.length > 72);
  const tone = subject > 72 ? 'bad' : subject > 50 ? 'warn' : 'ok';
  return (
    <div class="cg" aria-live="polite">
      <div class="cg-track" aria-hidden="true">
        <i class={`cg-fill is-${tone}`} style={`width:${Math.min(100, (subject / 72) * 100)}%`} />
        <b style="left:69.4%" />
      </div>
      <span class={`cg-text is-${tone}`}>
        {subject === 0 ? 'Subject: 50 / body: 72' : subject > 72 ? `Subject ${subject} — over 72` : subject > 50 ? `Subject ${subject} / 50` : `Subject ${subject} / 50`}
        {longBody > 0 && ` · line ${longBody + 1} over 72`}
      </span>
    </div>
  );
}

let handledFocus = 0;

function CommitBox({ cwd, status }: { cwd: string; status: GitStatus }) {
  const [msg, setMsg] = useState('');
  const [amend, setAmend] = useState(false);
  const [busy, setBusy] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const focusTick = useStore(gitUi, (s) => s.commitFocus);
  const merging = status.operation === 'merge';
  useEffect(() => { if (focusTick !== handledFocus) { handledFocus = focusTick; area.current?.focus(); } }, [focusTick]);

  const blocked = status.conflicted.length > 0;
  const hasStaged = status.staged.length > 0 || merging;
  const can = !!msg.trim() && (hasStaged || amend) && !blocked && !busy;
  const why = blocked ? 'Resolve the conflicts first' : !hasStaged && !amend ? 'Stage changes to commit' : !msg.trim() ? 'Write a message' : '';

  const toggleAmend = async () => {
    const next = !amend;
    setAmend(next);
    if (next && !msg) {
      try { const last = await gitService.git.log(cwd, 1); if (last[0]) setMsg(last[0].subject); } catch { /* the message stays empty */ }
    }
  };
  const submit = async (push: boolean) => {
    if (!can) return;
    setBusy(true);
    const ok = await commitChanges(cwd, msg.trim(), amend);
    setBusy(false);
    if (!ok) return;
    setMsg('');
    setAmend(false);
    if (push) typeInTerminal('git push');
  };

  return (
    <div class="cb">
      <textarea
        ref={area} class="cb-area" rows={3} value={msg} spellcheck={false} dir="auto"
        placeholder={merging ? 'Merge commit message' : 'Message (Ctrl+Enter to commit)'} aria-label="Commit message"
        onInput={(e) => setMsg((e.currentTarget as HTMLTextAreaElement).value)}
        onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void submit(false); } else if (e.key === 'Escape') (e.currentTarget as HTMLElement).blur(); }}
      />
      <Gauge message={msg} />
      <div class="cb-row">
        <button class="cb-amend" role="switch" aria-checked={amend} onClick={() => { void toggleAmend(); }}>
          <i class={`cb-sw${amend ? ' is-on' : ''}`} /> Amend
        </button>
        <span class="cb-why">{why}</span>
      </div>
      <div class="cb-actions">
        <button class="gbtn is-primary" disabled={!can} title={why || 'Commit · Ctrl+Enter'} onClick={() => { void submit(false); }}>
          <Icon name="gCommit" size={14} />{amend ? 'Amend commit' : 'Commit'}
        </button>
        <button class="gbtn" disabled={!can} title={why || 'Commit, then type “git push” in the terminal'} onClick={() => { void submit(true); }}>
          Commit & push
        </button>
      </div>
    </div>
  );
}

export function ChangesView({ cwd, status }: { cwd: string; status: GitStatus }) {
  const max = useStore(appStore, (s) => s.settings.gitMaxFiles);
  const total = status.staged.length + status.unstaged.length + status.untracked.length + status.conflicted.length;
  return (
    <div class="gp-changes">
      <div class="gp-scroll">
        <Section id="conflicts" title="Conflicts" files={status.conflicted} cwd={cwd} tone="danger" />
        <Section id="staged" title="Staged Changes" files={status.staged} cwd={cwd} tone="ok" />
        <Section id="changes" title="Changes" files={status.unstaged} cwd={cwd} tone="warn" />
        <Section id="untracked" title="Untracked" files={status.untracked} cwd={cwd} tone="info" />
        {status.truncated ? <p class="gp-more">+{status.truncated.toLocaleString()} more files not shown (limit {max.toLocaleString()}). Raise it in Settings → Git.</p> : null}
        {total === 0 && (
          <div class="gp-clean">
            <svg viewBox="0 0 120 90" width="120" height="90" aria-hidden="true">
              <circle cx="60" cy="46" r="30" fill="none" stroke="var(--success)" stroke-opacity=".35" stroke-width="2" />
              <circle cx="60" cy="46" r="21" fill="color-mix(in srgb, var(--success) 14%, transparent)" stroke="var(--success)" stroke-width="2" />
              <path d="m50 46 7 7 13-15" fill="none" stroke="var(--success)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
            <b>Working tree clean</b>
            <span>Nothing to commit on <em>{status.branch ?? status.head}</em>.</span>
          </div>
        )}
      </div>
      <CommitBox cwd={cwd} status={status} />
    </div>
  );
}
