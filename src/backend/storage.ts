/** localStorage behind try/catch with an in-memory fallback (private mode, quota, blocked storage). */
export interface StorageAdapter {
  load(key: string): Promise<string | null>;
  save(key: string, value: string): Promise<void>;
}

export function createStorageAdapter(prefix = 'kekenik.'): StorageAdapter {
  const memory = new Map<string, string>();
  return {
    async load(key) {
      try {
        const v = window.localStorage.getItem(prefix + key);
        if (v !== null) return v;
      } catch {
        /* storage unavailable — fall through to memory */
      }
      return memory.get(key) ?? null;
    },
    async save(key, value) {
      memory.set(key, value);
      try {
        window.localStorage.setItem(prefix + key, value);
      } catch {
        /* quota or blocked — memory copy keeps the session consistent */
      }
    },
  };
}
