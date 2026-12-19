import type { Backend } from '../backend/types';

/** Selections above this size are copied through a Blob built from slices (never one giant intermediate string copy). */
export const BIG_COPY = 1 << 20;
/** Pastes above this size are sent to the PTY in PASTE_CHUNK slices with a yield between them. */
export const BIG_PASTE = 64 * 1024;
export const PASTE_CHUNK = 4 * 1024;
const SLICE = 256 * 1024;

/** One macrotask hop through a MessageChannel: unlike `setTimeout(0)` it is neither clamped nor throttled while the window is in the background. */
const hopChannel = new MessageChannel();
const hopWaiters: (() => void)[] = [];
hopChannel.port1.onmessage = () => { hopWaiters.shift()?.(); };
export const yieldToMain = (): Promise<void> => new Promise((resolve) => { hopWaiters.push(resolve); hopChannel.port2.postMessage(0); });

/** End index for a slice starting at `from`, never cutting a surrogate pair in half. */
export function sliceEnd(text: string, from: number, size: number): number {
  let end = Math.min(text.length, from + size);
  if (end < text.length) {
    const c = text.charCodeAt(end - 1);
    if (c >= 0xd800 && c <= 0xdbff) end++;
  }
  return end;
}

export async function writeClipboardLarge(backend: Backend, text: string): Promise<void> {
  if (text.length <= BIG_COPY || typeof ClipboardItem === 'undefined' || !navigator.clipboard?.write) {
    await backend.clipboard.writeText(text);
    return;
  }
  const parts: string[] = [];
  for (let i = 0, n = 0; i < text.length; n++) {
    const end = sliceEnd(text, i, SLICE);
    parts.push(text.slice(i, end));
    i = end;
    if (n % 4 === 3) await yieldToMain();
  }
  await navigator.clipboard.write([new ClipboardItem({ 'text/plain': new Blob(parts, { type: 'text/plain' }) })]);
}

export const fmtBytes = (n: number): string => (n >= 1 << 20 ? `${(n / (1 << 20)).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
