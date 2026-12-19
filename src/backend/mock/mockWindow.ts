import { createStore } from '../../app/store';
import type { Backend } from '../types';

/** State of the simulated desktop window used by the web preview. */
export const mockWindowStore = createStore({ maximized: false, closed: false, minimized: false });

export const mockWindow: Backend['window'] = {
  async minimize() {
    mockWindowStore.set({ minimized: true });
    setTimeout(() => mockWindowStore.set({ minimized: false }), 650); // bounded: simulated taskbar restore
  },
  async toggleMaximize() { mockWindowStore.set((s) => ({ maximized: !s.maximized })); },
  async close() { mockWindowStore.set({ closed: true }); },
  async isMaximized() { return mockWindowStore.get().maximized; },
  async setAlwaysOnTop() { /* no-op in the browser */ },
  async startDragging() { /* the simulated window is fixed */ },
  onMaximizeChange(cb) {
    return mockWindowStore.subscribe((s, p) => { if (s.maximized !== p.maximized) cb(s.maximized); });
  },
};
