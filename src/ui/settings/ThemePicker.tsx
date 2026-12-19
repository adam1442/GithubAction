import { useEffect, useRef } from 'preact/hooks';
import { updateSettings } from '../../app/settings';
import { previewTheme } from '../../theme/themeStore';
import type { Theme } from '../../theme/themes';
import { Icon } from '../icons';

/** Mini terminal card: coloured spans only (no xterm instances), driven by the theme's own palette. */
export function ThemePreview({ theme }: { theme: Theme }) {
  const a = theme.terminal.ansi;
  const c = (i: number): string => `color:${a[i]}`;
  return (
    <div class="tcard-term" style={`background:${theme.terminal.background};color:${theme.terminal.foreground}`} aria-hidden="true">
      <div><span style={c(2)}>~/kekenik</span> <span style={c(5)}>main</span> <span style={c(4)}>❯</span> git status</div>
      <div><span style={c(3)}>M</span> <span style={c(6)}>src/app.ts</span> <span style={c(1)}>D</span> <span style={c(6)}>old.ts</span></div>
      <div><span style={c(2)}>✓</span> build passed in <span style={c(3)}>1.2s</span></div>
      <div><span style={c(1)}>error</span> <span style={c(4)}>README.md</span>:12 <span style={c(8)}>#a91f03c</span></div>
      <div class="tcard-dots">
        {[1, 2, 3, 4, 5, 6].map((i) => <i key={i} style={`background:${a[i]}`} />)}
        <i style={`background:${theme.accent.from}`} /><i style={`background:${theme.accent.via ?? theme.accent.to}`} />
        <i class="tcard-cursor" style={`background:${theme.terminal.cursor}`} />
      </div>
    </div>
  );
}

interface GridProps { themes: Theme[]; selectedId: string; onPick(t: Theme): void; compact?: boolean; label?: string }

/** Theme cards with live preview on hover / focus / arrow navigation; leaving the grid reverts to the committed theme. */
export function ThemeGrid({ themes, selectedId, onPick, compact, label = 'Themes' }: GridProps) {
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => () => previewTheme(null), []);

  const move = (e: KeyboardEvent): void => {
    const cards = Array.from(root.current!.querySelectorAll<HTMLButtonElement>('.tcard'));
    const i = cards.indexOf(document.activeElement as HTMLButtonElement);
    if (i < 0) return;
    let next = -1;
    if (e.key === 'ArrowRight') next = i + 1;
    else if (e.key === 'ArrowLeft') next = i - 1;
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const cur = cards[i];
      const dir = e.key === 'ArrowDown' ? 1 : -1;
      const cand = cards.filter((c) => (dir > 0 ? c.offsetTop > cur.offsetTop + 4 : c.offsetTop < cur.offsetTop - 4));
      const row = dir > 0 ? cand[0]?.offsetTop : cand[cand.length - 1]?.offsetTop;
      const inRow = cand.filter((c) => c.offsetTop === row);
      const target = inRow.reduce<HTMLButtonElement | null>((b, c) => (!b || Math.abs(c.offsetLeft - cur.offsetLeft) < Math.abs(b.offsetLeft - cur.offsetLeft) ? c : b), null);
      next = target ? cards.indexOf(target) : -1;
    } else return;
    e.preventDefault();
    cards[Math.max(0, Math.min(cards.length - 1, next < 0 ? i : next))].focus();
  };

  return (
    <div ref={root} class={`tgrid ${compact ? 'is-compact' : ''}`} role="listbox" aria-label={label} onKeyDown={move}
      onPointerLeave={() => previewTheme(null)} onFocusOut={(e) => { if (!root.current?.contains(e.relatedTarget as Node | null)) previewTheme(null); }}>
      {themes.map((t) => (
        <button key={t.id} type="button" role="option" aria-selected={t.id === selectedId} class={`tcard ${t.id === selectedId ? 'is-on' : ''}`}
          onPointerEnter={() => previewTheme(t)} onFocus={() => previewTheme(t)}
          onClick={() => { onPick(t); previewTheme(null); }}>
          <ThemePreview theme={t} />
          <span class="tcard-meta">
            <b>{t.name}</b>
            <em>{t.custom ? 'Custom' : t.type}</em>
            {t.id === selectedId && <span class="tcard-check"><Icon name="check" size={12} stroke={2.2} /></span>}
          </span>
        </button>
      ))}
    </div>
  );
}

export const pickTheme = (t: Theme): void => updateSettings({ themeId: t.id });
