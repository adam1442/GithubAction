import type { Backend } from './types';
import { createMockBackend } from './mock/mockBackend';
import { createTauriBackend } from './tauri';

let instance: Backend | null = null;
const DESKTOP = import.meta.env.VITE_TARGET === 'tauri';

/** Select the native backend at build time when possible; the web preview keeps Mock. */
export function getBackend(): Backend {
  if (!instance) {
    if (DESKTOP || (typeof window !== 'undefined' && window.__TAURI_INTERNALS__)) instance = createTauriBackend();
    else instance = createMockBackend();
  }
  return instance;
}

export type { Backend } from './types';
