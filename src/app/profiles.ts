import type { Backend, ProfileDef } from '../backend/types';
import { toast } from '../ui/Toasts';
import { appStore } from './store';

interface ProfilesFile {
  version: 1;
  custom: ProfileDef[];
  /** Edits to detected profiles, keyed by id. */
  overrides: Record<string, Partial<ProfileDef>>;
  /** Display order (ids). Unknown ids are ignored, new ones are appended. */
  order: string[];
  defaultId?: string;
}

const EDITABLE: (keyof ProfileDef)[] = ['name', 'args', 'cwd', 'env', 'icon', 'color', 'accent', 'themeId', 'fontSize', 'hidden', 'guardOverride'];
let backendRef: Backend | null = null;
let detected: ProfileDef[] = [];
let file: ProfilesFile = { version: 1, custom: [], overrides: {}, order: [] };
let timer: ReturnType<typeof setTimeout> | undefined;

function parseFile(raw: unknown): ProfilesFile | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Partial<ProfilesFile>;
  if (o.version !== 1 || !Array.isArray(o.custom) || typeof o.overrides !== 'object' || !Array.isArray(o.order)) return null;
  const custom = o.custom.filter((p): p is ProfileDef => !!p && typeof p.id === 'string' && typeof p.name === 'string' && typeof p.command === 'string' && Array.isArray(p.args))
    .map((p) => ({ ...p, kind: 'custom' as const, detected: false }));
  return { version: 1, custom, overrides: o.overrides ?? {}, order: o.order.filter((x): x is string => typeof x === 'string'), defaultId: typeof o.defaultId === 'string' ? o.defaultId : undefined };
}

function resolve(): void {
  const base = [...detected.map((p) => ({ ...p, ...(file.overrides[p.id] ?? {}), id: p.id, kind: p.kind, detected: true })), ...file.custom];
  const rank = (id: string) => { const i = file.order.indexOf(id); return i < 0 ? Number.MAX_SAFE_INTEGER : i; };
  const profiles = base.map((p, i) => ({ p, i })).sort((a, b) => rank(a.p.id) - rank(b.p.id) || a.i - b.i).map((x) => x.p);
  const legacy = appStore.get().settings.profileId;
  const pick = (id?: string) => profiles.find((p) => p.id === id && p.detected !== false);
  const defaultProfileId = (pick(file.defaultId) ?? profiles.find((p) => p.id === file.defaultId) ?? pick(legacy) ?? profiles.find((p) => p.detected) ?? profiles[0])?.id ?? '';
  appStore.set({ profiles, defaultProfileId });
}

function persistSoon(): void {
  clearTimeout(timer);
  timer = setTimeout(() => { void backendRef?.storage.save('profiles', JSON.stringify(file)); }, 500);
}
export function flushProfiles(): void {
  if (timer === undefined) return;
  clearTimeout(timer);
  timer = undefined;
  void backendRef?.storage.save('profiles', JSON.stringify(file));
}

function commit(): void { resolve(); persistSoon(); }

export async function initProfiles(backend: Backend): Promise<void> {
  backendRef = backend;
  detected = await backend.listProfiles();
  const raw = await backend.storage.load('profiles');
  if (raw) {
    let parsed: ProfilesFile | null = null;
    try { parsed = parseFile(JSON.parse(raw)); } catch { parsed = null; }
    if (parsed) file = parsed;
    else {
      await backend.storage.save('profiles.corrupt', raw);
      toast('Saved profiles were unreadable — defaults restored', 'warn', { duration: 4000 });
    }
  }
  resolve();
}

export const getProfile = (id: string): ProfileDef | undefined => appStore.get().profiles.find((p) => p.id === id);
export const profileOrDefault = (id: string): ProfileDef => getProfile(id) ?? getProfile(appStore.get().defaultProfileId) ?? appStore.get().profiles[0];
export const visibleProfiles = (): ProfileDef[] => appStore.get().profiles.filter((p) => !p.hidden);

export function newProfileId(): string { return `custom-${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`; }

/** Insert/update. Detected profiles only persist the editable fields as overrides. */
export function saveProfile(def: ProfileDef): void {
  if (def.detected) {
    const ov: Record<string, unknown> = {};
    for (const k of EDITABLE) if (def[k] !== undefined && (!Array.isArray(def[k]) || (def[k] as unknown[]).length || k === 'args')) ov[k] = def[k];
    file = { ...file, overrides: { ...file.overrides, [def.id]: ov as Partial<ProfileDef> } };
  } else {
    const exists = file.custom.some((p) => p.id === def.id);
    file = { ...file, custom: exists ? file.custom.map((p) => (p.id === def.id ? def : p)) : [...file.custom, def] };
    if (!file.order.includes(def.id)) file = { ...file, order: [...appStore.get().profiles.map((p) => p.id), def.id] };
  }
  commit();
}

export function duplicateProfile(id: string): ProfileDef | null {
  const src = getProfile(id);
  if (!src) return null;
  const copy: ProfileDef = { ...src, id: newProfileId(), name: `${src.name} copy`, kind: 'custom', detected: false, hidden: false, args: [...src.args], env: src.env ? { ...src.env } : undefined };
  const order = appStore.get().profiles.map((p) => p.id);
  order.splice(order.indexOf(id) + 1, 0, copy.id);
  file = { ...file, custom: [...file.custom, copy], order };
  commit();
  return copy;
}

export function deleteProfile(id: string): void {
  if (!file.custom.some((p) => p.id === id)) return;
  file = { ...file, custom: file.custom.filter((p) => p.id !== id), order: file.order.filter((x) => x !== id), defaultId: file.defaultId === id ? undefined : file.defaultId };
  commit();
}

export function reorderProfiles(from: number, to: number): void {
  const ids = appStore.get().profiles.map((p) => p.id);
  if (from === to || from < 0 || to < 0 || from >= ids.length || to >= ids.length) return;
  const [moved] = ids.splice(from, 1);
  ids.splice(to, 0, moved);
  file = { ...file, order: ids };
  commit();
}

export function setDefaultProfile(id: string): void {
  if (!getProfile(id)) return;
  file = { ...file, defaultId: id };
  commit();
}
