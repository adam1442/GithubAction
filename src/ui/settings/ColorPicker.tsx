import { useRef, useState } from 'preact/hooks';
import { hexToHsv, hsvToRgb, parseColor, rgba, toHex } from '../../theme/color';
import { Popover } from './Popover';

interface PickerProps { value: string; onChange(v: string): void; allowAlpha?: boolean }

const emit = (h: number, s: number, v: number, a: number, allowAlpha: boolean): string => {
  const rgb = hsvToRgb(h, s, v);
  return allowAlpha && a < 1 ? rgba(toHex(rgb), a) : toHex(rgb);
};

/** Compact picker: saturation/value square + hue slider (+ alpha) + hex input. No dependencies. */
export function ColorPicker({ value, onChange, allowAlpha }: PickerProps) {
  const parsed = parseColor(value) ?? [0, 0, 0, 1];
  const [hsv, setHsv] = useState<[number, number, number]>(() => hexToHsv(toHex(parsed)));
  const [alpha, setAlpha] = useState(parsed[3]);
  const [text, setText] = useState(value);
  const sv = useRef<HTMLDivElement>(null);
  const hue = useRef<HTMLDivElement>(null);
  const alp = useRef<HTMLDivElement>(null);
  const last = useRef(value);

  // follow external changes (e.g. reset) without fighting our own emissions
  if (value !== last.current) {
    last.current = value;
    const p = parseColor(value);
    if (p) { const n = hexToHsv(toHex(p)); if (toHex(hsvToRgb(...hsv)) !== toHex(p)) setHsv([p[0] === p[1] && p[1] === p[2] ? hsv[0] : n[0], n[1], n[2]]); setAlpha(p[3]); }
    setText(value);
  }

  const push = (h: number, s: number, v: number, a: number): void => {
    const out = emit(h, s, v, a, !!allowAlpha);
    last.current = out;
    setHsv([h, s, v]);
    setAlpha(a);
    setText(out);
    onChange(out);
  };

  const drag = (el: HTMLDivElement | null, fn: (x: number, y: number) => void) => (e: PointerEvent): void => {
    if (!el) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent): void => {
      const r = el.getBoundingClientRect();
      fn(Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width)), Math.min(1, Math.max(0, (ev.clientY - r.top) / r.height)));
    };
    move(e);
    const up = (): void => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };

  const key = (fn: (d: number) => void) => (e: KeyboardEvent): void => {
    const step = e.shiftKey ? 0.1 : 0.02;
    const d = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? step : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -step : 0;
    if (d) { e.preventDefault(); fn(d); }
  };
  const [h, s, v] = hsv;
  const clamp = (n: number, hi = 1): number => Math.min(hi, Math.max(0, n));

  return (
    <div class="k-picker">
      <div ref={sv} class="k-sv" style={`--hue:${Math.round(h)}`} tabIndex={0} role="slider" aria-label="Saturation and brightness" aria-valuetext={`${Math.round(s * 100)}% saturation, ${Math.round(v * 100)}% brightness`}
        onPointerDown={drag(sv.current, (x, y) => push(h, x, 1 - y, alpha))}
        onKeyDown={(e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') key((d) => push(h, clamp(s + d), v, alpha))(e); else key((d) => push(h, s, clamp(v + d), alpha))(e); }}>
        <i style={`left:${s * 100}%;top:${(1 - v) * 100}%;background:${toHex(hsvToRgb(h, s, v))}`} />
      </div>
      <div ref={hue} class="k-hue" tabIndex={0} role="slider" aria-label="Hue" aria-valuemin={0} aria-valuemax={360} aria-valuenow={Math.round(h)}
        onPointerDown={drag(hue.current, (x) => push(x * 359.9, s, v, alpha))} onKeyDown={key((d) => push(clamp(h / 360 + d) * 359.9, s, v, alpha))}>
        <i style={`left:${(h / 360) * 100}%`} />
      </div>
      {allowAlpha && (
        <div ref={alp} class="k-alpha" style={`--c:${toHex(hsvToRgb(h, s, v))}`} tabIndex={0} role="slider" aria-label="Opacity" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(alpha * 100)}
          onPointerDown={drag(alp.current, (x) => push(h, s, v, Math.round(x * 100) / 100))} onKeyDown={key((d) => push(h, s, v, clamp(Math.round((alpha + d) * 100) / 100)))}>
          <i style={`left:${alpha * 100}%`} />
        </div>
      )}
      <div class="k-hexrow">
        <span class="k-chip" style={`background:${text && parseColor(text) ? text : 'transparent'}`} />
        <input class="input mono" value={text} spellcheck={false} aria-label="Colour value" maxLength={32}
          onInput={(e) => {
            const t = (e.currentTarget as HTMLInputElement).value;
            setText(t);
            const p = parseColor(t.startsWith('#') || t.startsWith('rgb') ? t : `#${t}`);
            if (p) { const n = hexToHsv(toHex(p)); const out = allowAlpha && p[3] < 1 ? rgba(toHex(p), p[3]) : toHex(p); last.current = out; setHsv([p[0] === p[1] && p[1] === p[2] ? h : n[0], n[1], n[2]]); setAlpha(p[3]); onChange(out); }
          }}
          onBlur={() => setText(last.current)} />
      </div>
    </div>
  );
}

interface FieldProps { value: string; onChange(v: string): void; allowAlpha?: boolean; label: string; emptyLabel?: string; onClear?(): void; class?: string }

/** Swatch button + hex readout that opens the picker in a popover. */
export function ColorField({ value, onChange, allowAlpha, label, emptyLabel, onClear, class: cls }: FieldProps) {
  const btn = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const shown = value || '';
  return (
    <span class={`k-color ${cls ?? ''}`}>
      <button ref={btn} type="button" class={`k-swatch ${shown ? '' : 'is-empty'}`} aria-label={`${label}: ${shown || emptyLabel || 'none'}`} aria-expanded={open} style={shown ? `--c:${shown}` : ''} onClick={() => setOpen(!open)} />
      {open && btn.current && (
        <Popover anchor={btn.current} width={236} height={allowAlpha ? 272 : 252} onClose={() => setOpen(false)}>
          <ColorPicker value={shown || '#7c5cff'} onChange={onChange} allowAlpha={allowAlpha} />
        </Popover>
      )}
      <span class="k-colortext">{shown || emptyLabel || ''}</span>
      {onClear && shown && <button type="button" class="k-linkbtn" onClick={onClear}>Reset</button>}
    </span>
  );
}
