import { iconSvg, type IconName } from './icons';

export type ToastKind = 'info' | 'success' | 'warn' | 'danger';
const ICON: Record<ToastKind, IconName> = { info: 'info', success: 'checkCircle', warn: 'alertTriangle', danger: 'alertCircle' };
const MAX_VISIBLE = 4;
const shown = new Set<string>();
const killers = new WeakMap<HTMLElement, () => void>();
let host: HTMLElement | null = null;

/** Small glass toast, bottom-right. `once` de-duplicates by key for the session. Every timer is one-shot and cleared on removal. */
export function toast(message: string, kind: ToastKind = 'info', opts: { duration?: number; once?: string } = {}): void {
  if (opts.once) {
    if (shown.has(opts.once)) return;
    shown.add(opts.once);
  }
  if (!host) {
    host = document.createElement('div');
    host.className = 'toasts';
    host.setAttribute('role', 'status');
    host.setAttribute('aria-live', 'polite');
    document.body.appendChild(host);
  }
  const el = document.createElement('div');
  el.className = `toast is-${kind}`;
  const icon = document.createElement('span');
  icon.className = 'toast-icon';
  icon.innerHTML = iconSvg(ICON[kind], 16);
  const text = document.createElement('span');
  text.textContent = message;
  el.append(icon, text);
  host.appendChild(el);

  let life = 0;
  let fallback = 0;
  let leaving = false;
  const remove = (): void => { window.clearTimeout(life); window.clearTimeout(fallback); el.remove(); };
  const leave = (): void => {
    if (leaving) return;
    leaving = true;
    window.clearTimeout(life);
    el.classList.add('is-leaving');
    el.addEventListener('animationend', remove, { once: true });
    fallback = window.setTimeout(remove, 400); // when animations are disabled
  };
  killers.set(el, remove);
  el.addEventListener('click', leave);
  life = window.setTimeout(leave, opts.duration ?? 2600);
  while (host.childElementCount > MAX_VISIBLE) killers.get(host.firstElementChild as HTMLElement)?.();
}
