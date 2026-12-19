import '../../styles/settings.css';
import type { ComponentChildren } from 'preact';
import { useRef, useState } from 'preact/hooks';
import { Icon } from '../icons';
import { Popover } from './Popover';

export function Switch({ on, onChange, label, disabled }: { on: boolean; onChange(v: boolean): void; label: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} disabled={disabled} class={`k-switch ${on ? 'is-on' : ''}`} onClick={() => onChange(!on)}>
      <i />
    </button>
  );
}

interface SliderProps { value: number; min: number; max: number; step?: number; onChange(v: number): void; label: string; format?(v: number): string; disabled?: boolean }

/** Native range input (full keyboard/AT support) with a custom filled track. */
export function Slider({ value, min, max, step = 1, onChange, label, format, disabled }: SliderProps) {
  const p = ((value - min) / (max - min)) * 100;
  return (
    <span class="k-slider">
      <input type="range" min={min} max={max} step={step} value={value} disabled={disabled} aria-label={label} style={`--p:${p}%`}
        onInput={(e) => onChange(+(e.currentTarget as HTMLInputElement).value)} />
      <output>{format ? format(value) : value}</output>
    </span>
  );
}

interface StepperProps { value: number; min: number; max: number; step?: number; onChange(v: number): void; label: string; unit?: string; disabled?: boolean; decimals?: number }

export function Stepper({ value, min, max, step = 1, onChange, label, unit, disabled, decimals = 0 }: StepperProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const set = (v: number): void => onChange(+Math.min(max, Math.max(min, v)).toFixed(decimals));
  const commit = (): void => { if (draft !== null) { const n = parseFloat(draft); if (Number.isFinite(n)) set(n); setDraft(null); } };
  return (
    <span class={`k-stepper ${disabled ? 'is-disabled' : ''}`}>
      <button type="button" aria-label={`Decrease ${label}`} disabled={disabled || value <= min} onClick={() => set(value - step)}><Icon name="minus" size={13} stroke={2} /></button>
      <input inputMode="decimal" aria-label={label} disabled={disabled} value={draft ?? value.toFixed(decimals)} onInput={(e) => setDraft((e.currentTarget as HTMLInputElement).value)} onBlur={commit}
        onKeyDown={(e) => { if (e.key === 'Enter') commit(); else if (e.key === 'ArrowUp') { e.preventDefault(); set(value + step); } else if (e.key === 'ArrowDown') { e.preventDefault(); set(value - step); } }} />
      {unit && <em>{unit}</em>}
      <button type="button" aria-label={`Increase ${label}`} disabled={disabled || value >= max} onClick={() => set(value + step)}><Icon name="plus" size={13} stroke={2} /></button>
    </span>
  );
}

export interface Option<T extends string> { value: T; label: string; hint?: string }

export function Segmented<T extends string>({ value, options, onChange, label, disabled }: { value: T; options: Option<T>[]; onChange(v: T): void; label: string; disabled?: boolean }) {
  const i = Math.max(0, options.findIndex((o) => o.value === value));
  return (
    <div class={`k-seg ${disabled ? 'is-disabled' : ''}`} role="radiogroup" aria-label={label} style={`--n:${options.length};--i:${i}`}
      onKeyDown={(e) => {
        const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
        if (d && !disabled) { e.preventDefault(); onChange(options[(i + d + options.length) % options.length].value); }
      }}>
      <i class="k-seg-thumb" />
      {options.map((o) => (
        <button key={o.value} type="button" role="radio" aria-checked={o.value === value} tabIndex={o.value === value ? 0 : -1} disabled={disabled} title={o.hint} class={o.value === value ? 'is-on' : ''} onClick={() => onChange(o.value)}>{o.label}</button>
      ))}
    </div>
  );
}

export function Select<T extends string>({ value, options, onChange, label, disabled, width = 220 }: { value: T; options: Option<T>[]; onChange(v: T): void; label: string; disabled?: boolean; width?: number }) {
  const btn = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [focus, setFocus] = useState(0);
  const cur = options.find((o) => o.value === value);
  const openIt = (): void => { setFocus(Math.max(0, options.findIndex((o) => o.value === value))); setOpen(true); };
  const pick = (o: Option<T>): void => { onChange(o.value); setOpen(false); btn.current?.focus(); };
  return (
    <span class="k-select" style={`width:${width}px`}>
      <button ref={btn} type="button" class="k-select-btn" disabled={disabled} aria-haspopup="listbox" aria-expanded={open} aria-label={`${label}: ${cur?.label ?? ''}`}
        onClick={() => (open ? setOpen(false) : openIt())}
        onKeyDown={(e) => { if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); openIt(); } }}>
        <span>{cur?.label ?? value}</span>
        <Icon name="chevronDown" size={14} />
      </button>
      {open && btn.current && (
        <Popover anchor={btn.current} width={Math.max(width, 180)} height={Math.min(300, options.length * 34 + 12)} onClose={() => setOpen(false)} class="k-listbox">
          <div role="listbox" tabIndex={-1} ref={(el) => el?.focus({ preventScroll: true })} aria-label={label}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') { e.preventDefault(); setFocus((f) => Math.min(options.length - 1, f + 1)); }
              else if (e.key === 'ArrowUp') { e.preventDefault(); setFocus((f) => Math.max(0, f - 1)); }
              else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(options[focus]); }
              else if (e.key === 'Tab') setOpen(false);
            }}>
            {options.map((o, idx) => (
              <div key={o.value} role="option" aria-selected={o.value === value} class={`k-option ${idx === focus ? 'is-focus' : ''} ${o.value === value ? 'is-on' : ''}`}
                onPointerEnter={() => setFocus(idx)} onClick={() => pick(o)} ref={(el) => { if (el && idx === focus) el.scrollIntoView({ block: 'nearest' }); }}>
                <span>{o.label}</span>
                {o.hint && <small>{o.hint}</small>}
                {o.value === value && <Icon name="check" size={14} stroke={2} />}
              </div>
            ))}
          </div>
        </Popover>
      )}
    </span>
  );
}

export function TextInput({ value, onChange, label, placeholder, mono, width = 260, disabled }: { value: string; onChange(v: string): void; label: string; placeholder?: string; mono?: boolean; width?: number; disabled?: boolean }) {
  return <input class={`input ${mono ? 'mono' : ''}`} style={`width:${width}px`} value={value} placeholder={placeholder} disabled={disabled} spellcheck={false} aria-label={label} onInput={(e) => onChange((e.currentTarget as HTMLInputElement).value)} />;
}

export function Keycaps({ keys }: { keys: string[] }) {
  return <span class="k-keys">{keys.map((k, i) => <kbd key={`${k}${i}`}>{k}</kbd>)}</span>;
}

/** One labelled setting: title + description on the left, control on the right (or below when `wide`). */
export function Row({ id, title, desc, children, wide, disabled, note, query }: { id: string; title: string; desc: string; children: ComponentChildren; wide?: boolean; disabled?: boolean; note?: string; query?: string }) {
  return (
    <div class={`srow ${wide ? 'is-wide' : ''} ${disabled ? 'is-disabled' : ''}`} data-setting={id}>
      <div class="srow-text">
        <h4>{mark(title, query)}</h4>
        <p>{mark(desc, query)}</p>
        {note && <p class="srow-note"><Icon name="info" size={12} /> {note}</p>}
      </div>
      <div class="srow-ctl">{children}</div>
    </div>
  );
}

/** Wraps case-insensitive matches of `q` in <mark>. */
export function mark(text: string, q?: string): ComponentChildren {
  const needle = q?.trim().toLowerCase();
  if (!needle) return text;
  const out: ComponentChildren[] = [];
  const low = text.toLowerCase();
  let at = 0;
  for (let i = low.indexOf(needle); i >= 0; i = low.indexOf(needle, at)) {
    if (i > at) out.push(text.slice(at, i));
    out.push(<mark key={i}>{text.slice(i, i + needle.length)}</mark>);
    at = i + needle.length;
  }
  out.push(text.slice(at));
  return out;
}
