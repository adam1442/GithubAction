/** Tiny typed pub/sub store. Immutable updates, shallow-merge patches, no dependencies. */
export type Listener<T> = (state: T, prev: T) => void;

export interface Store<T extends object> {
  get(): T;
  set(patch: Partial<T> | ((s: T) => Partial<T>)): void;
  subscribe(fn: Listener<T>): () => void;
}

export function createStore<T extends object>(initial: T): Store<T> {
  let state = initial;
  const listeners = new Set<Listener<T>>();
  return {
    get: () => state,
    set(patch) {
      const next = typeof patch === 'function' ? patch(state) : patch;
      const changed = (Object.keys(next) as (keyof T)[]).some((k) => next[k] !== state[k]);
      if (!changed) return;
      const prev = state;
      state = { ...state, ...next };
      listeners.forEach((fn) => fn(state, prev));
    },
    subscribe(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
  };
}

import type { ProfileDef } from '../backend/types';
import { emptyWorkspace, type Workspace } from '../layout/workspace';
import { defaultSettings, type Settings } from './settingsSchema';

export { defaultSettings };
export type { Settings };

export interface TabFlags { activity?: boolean; bell?: boolean; /** A long command finished while this tab was in the background. */ done?: { ok: boolean; ms: number } }

export interface AppState {
  backendKind: 'mock' | 'tauri';
  maximized: boolean;
  closed: boolean;
  ready: boolean;
  /** Size of the focused pane. */
  cols: number;
  rows: number;
  workspace: Workspace;
  /** Resolved profiles (detected + custom, overrides applied, display order). */
  profiles: ProfileDef[];
  defaultProfileId: string;
  flags: Record<string, TabFlags>;
  settings: Settings;
}

export const appStore = createStore<AppState>({
  backendKind: 'mock',
  maximized: false,
  closed: false,
  ready: false,
  cols: 0,
  rows: 0,
  workspace: emptyWorkspace,
  profiles: [],
  defaultProfileId: '',
  flags: {},
  settings: defaultSettings,
});
