/** Pointer-driven list reordering with transform-only FLIP-style feedback (no layout animation libs). */
export interface ReorderOptions {
  event: PointerEvent;
  els: HTMLElement[];
  index: number;
  axis: 'x' | 'y';
  gap?: number;
  onActiveChange?(active: boolean): void;
  onCommit(from: number, to: number): void;
}

const SETTLE_MS = 150;

export function beginReorder(o: ReorderOptions): void {
  const { els, index, axis } = o;
  const el = els[index];
  if (!el) return;
  const gap = o.gap ?? 0;
  const rects = els.map((x) => x.getBoundingClientRect());
  const start = axis === 'x' ? o.event.clientX : o.event.clientY;
  const lo = (r: DOMRect) => (axis === 'x' ? r.left : r.top);
  const hi = (r: DOMRect) => (axis === 'x' ? r.right : r.bottom);
  const size = hi(rects[index]) - lo(rects[index]);
  const translate = (d: number) => (axis === 'x' ? `translate3d(${d}px,0,0)` : `translate3d(0,${d}px,0)`);
  let dragging = false;
  let to = index;

  const onMove = (ev: PointerEvent) => {
    const raw = (axis === 'x' ? ev.clientX : ev.clientY) - start;
    if (!dragging) {
      if (Math.abs(raw) < 5) return;
      dragging = true;
      el.classList.add('is-dragging');
      els.forEach((x, i) => { if (i !== index) x.classList.add('is-shifting'); });
      o.onActiveChange?.(true);
    }
    const d = Math.min(lo(rects[els.length - 1]) + (hi(rects[els.length - 1]) - lo(rects[els.length - 1])) - hi(rects[index]), Math.max(lo(rects[0]) - lo(rects[index]), raw));
    el.style.transform = translate(d);
    const center = lo(rects[index]) + size / 2 + d;
    to = index;
    rects.forEach((r, j) => {
      const c = (lo(r) + hi(r)) / 2;
      if (j < index && center < c) to = Math.min(to, j);
      if (j > index && center > c) to = Math.max(to, j);
    });
    els.forEach((x, j) => {
      if (j === index) return;
      const shift = j > index && j <= to ? -(size + gap) : j < index && j >= to ? size + gap : 0;
      x.style.transform = shift ? translate(shift) : '';
    });
  };

  const finish = (commit: boolean) => {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', onCancel);
    window.removeEventListener('keydown', onKey, true);
    if (!dragging) return;
    const target = commit ? to : index;
    const settle = target === index ? 0 : target > index ? hi(rects[target]) - hi(rects[index]) : lo(rects[target]) - lo(rects[index]);
    el.classList.add('is-settling');
    el.style.transform = translate(settle);
    if (!commit) els.forEach((x, j) => { if (j !== index) x.style.transform = ''; });
    window.addEventListener('click', (ev) => ev.stopPropagation(), { capture: true, once: true });
    setTimeout(() => {
      els.forEach((x) => { x.style.transition = 'none'; x.style.transform = ''; x.classList.remove('is-dragging', 'is-shifting', 'is-settling'); });
      o.onActiveChange?.(false);
      if (commit && target !== index) o.onCommit(index, target);
      requestAnimationFrame(() => els.forEach((x) => { x.style.transition = ''; }));
    }, SETTLE_MS);
  };
  const onUp = () => finish(true);
  const onCancel = () => finish(false);
  const onKey = (ev: KeyboardEvent) => { if (ev.key === 'Escape') { ev.stopPropagation(); finish(false); } };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', onCancel);
  window.addEventListener('keydown', onKey, true);
}
