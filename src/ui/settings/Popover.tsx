import { render, h, type ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef } from 'preact/hooks';

/** Popover stack: Esc / outside click close the top-most popover before the surrounding dialog sees the key. */
const stack: (() => void)[] = [];
export function closeTopPopover(): boolean {
  const top = stack.pop();
  if (!top) return false;
  top();
  return true;
}
export const hasPopover = (): boolean => stack.length > 0;

export function useRegisterPopover(close: () => void): void {
  const ref = useRef(close);
  ref.current = close;
  useEffect(() => {
    const fn = (): void => ref.current();
    stack.push(fn);
    return () => { const i = stack.indexOf(fn); if (i >= 0) stack.splice(i, 1); };
  }, []);
}

interface PopoverProps {
  anchor: HTMLElement;
  onClose(): void;
  width?: number;
  /** Preferred height used for the flip-above decision. */
  height?: number;
  align?: 'start' | 'end';
  class?: string;
  children: ComponentChildren;
}

function Body({ anchor, onClose, width = 240, height = 260, align = 'start', class: cls, children }: PopoverProps) {
  const el = useRef<HTMLDivElement>(null);
  useRegisterPopover(onClose);
  useLayoutEffect(() => {
    const r = anchor.getBoundingClientRect();
    const node = el.current!;
    const h2 = node.offsetHeight || height;
    const w = node.offsetWidth || width;
    let left = align === 'end' ? r.right - w : r.left;
    left = Math.max(8, Math.min(left, window.innerWidth - w - 8));
    const below = r.bottom + 6;
    const top = below + h2 > window.innerHeight - 8 ? Math.max(8, r.top - h2 - 6) : below;
    node.style.left = `${left}px`;
    node.style.top = `${top}px`;
    node.classList.add('is-ready');
  }, []);
  useEffect(() => {
    const down = (e: PointerEvent): void => {
      const t = e.target as Node;
      if (el.current?.contains(t) || anchor.contains(t)) return;
      onClose();
    };
    document.addEventListener('pointerdown', down, true);
    return () => document.removeEventListener('pointerdown', down, true);
  }, []);
  return <div ref={el} class={`k-pop ${cls ?? ''}`} style={`width:${width}px`} data-popover>{children}</div>;
}

/** Renders `children` into <body> (escapes the dialog's transform/overflow) with fixed positioning next to `anchor`. */
export function Popover(props: PopoverProps) {
  const host = useRef<HTMLDivElement | null>(null);
  if (!host.current) { host.current = document.createElement('div'); host.current.className = 'k-pop-host'; document.body.append(host.current); }
  useEffect(() => () => { render(null, host.current!); host.current?.remove(); host.current = null; }, []);
  useEffect(() => { render(h(Body, props), host.current!); });
  return null;
}
