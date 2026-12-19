import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { closeMenu, uiStore, type MenuItem, type MenuState } from '../app/ui';
import { getController } from '../app/controller';
import { keycaps } from '../app/keybindings';
import { SWATCHES } from '../app/palette';
import { Icon } from './icons';
import { useStore } from './hooks';

export function MenuHost() {
  const menu = useStore(uiStore, (s) => s.menu);
  return menu ? <MenuView key={menu.id} menu={menu} /> : null;
}

const isStop = (it: MenuItem) => (it.type === 'item' && !it.disabled) || it.type === 'swatches';

function MenuView({ menu }: { menu: MenuState }) {
  const ref = useRef<HTMLDivElement>(null);
  const opener = useRef<Element | null>(document.activeElement);
  const viaKeyboard = useRef((document.activeElement as HTMLElement | null)?.matches?.(':focus-visible') ?? false);
  const [pos, setPos] = useState<{ left: number; top: number; origin: string } | null>(null);
  const [focus, setFocus] = useState(-1);
  const [sub, setSub] = useState(0);
  const stops = menu.items.map((it, i) => (isStop(it) ? i : -1)).filter((i) => i >= 0);

  useLayoutEffect(() => {
    const el = ref.current!;
    const width = el.offsetWidth; // offset* ignores the entry scale transform
    const height = el.offsetHeight;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let left = menu.align === 'right' ? menu.x - width : menu.x;
    let top = menu.y;
    let oy = 'top';
    if (top + height > vh - 8) { top = Math.max(8, menu.y - height - 8); oy = 'bottom'; }
    left = Math.max(8, Math.min(left, vw - width - 8));
    setPos({ left, top, origin: `${menu.align === 'right' ? 'right' : 'left'} ${oy}` });
  }, [menu]);

  useEffect(() => {
    ref.current?.focus();
    return () => {
      const a = document.activeElement;
      if (!a || a === document.body || ref.current?.contains(a)) {
        const o = opener.current as HTMLElement | null;
        if (viaKeyboard.current && o?.isConnected && o.closest('.titlebar')) o.focus();
        else getController().focusActive();
      }
    };
  }, []);

  const choose = (it: MenuItem, subIdx = 0) => {
    if (it.type === 'item') { closeMenu(); it.onSelect(); }
    else if (it.type === 'swatches') { closeMenu(); it.onPick(subIdx < SWATCHES.length ? SWATCHES[subIdx].hex : null); }
  };

  const onKey = (e: KeyboardEvent) => {
    const k = e.key;
    const pos0 = stops.indexOf(focus);
    const cur = menu.items[focus];
    if (k === 'Escape') { e.preventDefault(); closeMenu(); }
    else if (k === 'ArrowDown' || k === 'ArrowUp') {
      e.preventDefault();
      const n = stops.length;
      if (!n) return;
      setFocus(stops[pos0 < 0 ? (k === 'ArrowDown' ? 0 : n - 1) : (pos0 + (k === 'ArrowDown' ? 1 : n - 1)) % n]);
    } else if (k === 'Home' || k === 'End') { e.preventDefault(); setFocus(stops[k === 'Home' ? 0 : stops.length - 1] ?? -1); }
    else if ((k === 'ArrowLeft' || k === 'ArrowRight') && cur?.type === 'swatches') { e.preventDefault(); setSub((s) => Math.max(0, Math.min(SWATCHES.length, s + (k === 'ArrowRight' ? 1 : -1)))); }
    else if (k === 'Enter' || k === ' ') { e.preventDefault(); if (cur) choose(cur, sub); }
    else if (k === 'Tab') { e.preventDefault(); closeMenu(); }
  };

  return (
    <>
      <div class="menu-backdrop" onPointerDown={() => closeMenu()} onContextMenu={(e) => { e.preventDefault(); closeMenu(); }} />
      <div
        ref={ref} class={`menu${pos ? ' is-ready' : ''}`} data-menu role="menu" tabIndex={-1} onKeyDown={onKey}
        style={`left:${pos?.left ?? menu.x}px;top:${pos?.top ?? menu.y}px;transform-origin:${pos?.origin ?? 'top left'};min-width:${menu.minWidth ?? 200}px`}
      >
        {menu.items.map((it, i) => {
          if (it.type === 'sep') return <div key={i} class="menu-sep" role="separator" />;
          if (it.type === 'label') return <div key={i} class="menu-label">{it.text}</div>;
          if (it.type === 'swatches') {
            return (
              <div key={i} class={`menu-swatches${focus === i ? ' is-focus' : ''}`} role="group" aria-label="Color">
                {SWATCHES.map((s, j) => (
                  <button key={s.id} class={`swatch${it.value === s.hex ? ' is-on' : ''}${focus === i && sub === j ? ' is-focus' : ''}`} style={`--sw:${s.hex}`} aria-label={s.name} tabIndex={-1} onClick={() => choose(it, j)} />
                ))}
                <button class={`swatch is-none${!it.value ? ' is-on' : ''}${focus === i && sub === SWATCHES.length ? ' is-focus' : ''}`} aria-label="No color" tabIndex={-1} onClick={() => choose(it, SWATCHES.length)}><Icon name="x" size={11} stroke={2} /></button>
              </div>
            );
          }
          return (
            <button
              key={i} role="menuitem" tabIndex={-1} disabled={it.disabled}
              class={`menu-item${focus === i ? ' is-focus' : ''}${it.danger ? ' is-danger' : ''}`}
              onPointerMove={() => { if (focus !== i && !it.disabled) setFocus(i); }}
              onClick={() => choose(it)}
            >
              <span class="mi-icon" style={it.iconColor ? `color:${it.iconColor}` : undefined}>{it.icon && <Icon name={it.icon} size={15} />}</span>
              <span class="mi-label">{it.label}</span>
              {it.badge && <span class="mi-badge">{it.badge}</span>}
              {it.shortcut && <span class="mi-keys">{keycaps(it.shortcut).map((c) => <kbd key={c}>{c}</kbd>)}</span>}
              {it.checked && <Icon name="check" size={14} class="mi-check" />}
            </button>
          );
        })}
      </div>
    </>
  );
}
