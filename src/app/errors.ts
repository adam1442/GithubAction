import { getBackend } from '../backend';
import { toast } from '../ui/Toasts';

const IGNORED = /ResizeObserver loop|AbortError|Aborted|Script error/i;

/** Non-fatal runtime errors surface as a (de-duplicated) toast instead of failing silently. */
export function installErrorToasts(): void {
  const report = (raw: unknown): void => {
    const msg = raw instanceof Error ? raw.message : typeof raw === 'string' ? raw : '';
    if (!msg || IGNORED.test(msg)) return;
    try { getBackend().system.logFrontend?.('error', raw instanceof Error ? `${raw.message} ${raw.stack ?? ''}` : msg); } catch { /* backend not ready */ }
    toast(`Something went wrong — ${msg.slice(0, 110)}`, 'danger', { once: msg.slice(0, 80), duration: 4200 });
  };
  window.addEventListener('error', (e) => report(e.error ?? e.message));
  window.addEventListener('unhandledrejection', (e) => report(e.reason));
}
