import { createStore } from '../app/store';

/** Facts about the focused terminal that the status bar mirrors (published by `TerminalView`, never polled). */
export const termStatus = createStore<{ rtl: boolean; mouse: boolean; alt: boolean }>({ rtl: false, mouse: false, alt: false });
