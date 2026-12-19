import type { Backend } from './types';
import { createMockBackend } from './mock/mockBackend';
import { createTauriBackend } from './tauri';

let instance: Backend | null = null;

/** The desktop build (`vite build --mode desktop`, VITE_TARGET=tauri) never ships the Mock: the branch below is constant-folded away. */
const DESKTOP_BUILD = import.meta.env.VITE_TARGET === 'tauri';

/** Tauri backend when running inside the desktop shell, otherwise the simulated Mock backend (web preview). */
export function getBackend(): Backend {
  if (!instance) {
    if (DESKTOP_BUILD) instance = createTauriBackend();
    else instance = typeof window !== 'undefined' && window.__TAURI_INTERNALS__ ? createTauriBackend() : createMockBackend();
  }
  return instance;
}

export type { Backend } from './types';
