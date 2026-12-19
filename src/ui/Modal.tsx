import type { ComponentChildren } from 'preact';
import { useEffect, useRef } from 'preact/hooks';
import { getController } from '../app/controller';
import { Icon } from './icons';

interface ModalProps {
  title: string;
  subtitle?: string;
  icon?: string;
  width?: number | string;
  /** No header/footer chrome: the child renders the whole dialog (settings). */
  bare?: boolean;
  className?: string;
  onClose(): void;
  onSubmit?(): void;
  children: ComponentChildren;
  footer?: ComponentChildren;
  headerExtra?: ComponentChildren;
}

const FOCUSABLE = 'button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])';

/** Animated dialog shell: backdrop click / Esc close, focus trap, focus restore. */
export function Modal({ title, subtitle, icon, width = 560, bare, className, onClose, onSubmit, children, footer, headerExtra }: ModalProps) {
  const ref = useRef<HTMLElement>(null);
  const opener = useRef<Element | null>(document.activeElement);
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    const el = ref.current!;
    const focusables = () => Array.from(el.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((x) => x.offsetParent !== null);
    (el.querySelector<HTMLElement>('[data-autofocus]') ?? focusables()[1] ?? focusables()[0] ?? el).focus();
    const onEsc = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close.current(); } };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Tab') return;
      const f = focusables();
      if (!f.length) return;
      const first = f[0];
      const last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    };
    el.addEventListener('keydown', onKey);
    document.addEventListener('keydown', onEsc, true);
    return () => {
      el.removeEventListener('keydown', onKey);
      document.removeEventListener('keydown', onEsc, true);
      const a = document.activeElement;
      if (!a || a === document.body || el.contains(a)) {
        const o = opener.current as HTMLElement | null;
        if (o?.isConnected && !o.closest('.modal')) o.focus(); else getController().focusActive();
      }
    };
  }, []);

  const Tag = (onSubmit ? 'form' : 'div') as 'div';
  return (
    <div class="modal-backdrop" data-modal onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <Tag
        ref={ref as never} class={`modal${bare ? ' is-bare' : ''}${className ? ` ${className}` : ''}`} role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} style={`width:${typeof width === 'number' ? `${width}px` : width}`}
        {...(onSubmit ? { onSubmit: (e: Event) => { e.preventDefault(); onSubmit(); }, noValidate: true } : {})}
      >
        {bare ? children : <>
        <header class="modal-head">
          {icon && <span class="modal-icon"><Icon name={icon} size={16} /></span>}
          <div class="modal-titles">
            <h2>{title}</h2>
            {subtitle && <p>{subtitle}</p>}
          </div>
          {headerExtra}
          <button type="button" class="icon-btn modal-x" aria-label="Close" onClick={onClose}><Icon name="x" size={15} /></button>
        </header>
        <div class="modal-body">{children}</div>
        {footer && <footer class="modal-foot">{footer}</footer>}
        </>}
      </Tag>
    </div>
  );
}
