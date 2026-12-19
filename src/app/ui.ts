import { createStore } from './store';

export type PaletteMode = 'commands' | 'themes' | 'tabs' | 'profiles' | 'settings' | 'help';

export type ModalState =
  | { kind: 'shortcuts' }
  | { kind: 'profiles' }
  | { kind: 'settings'; section?: string }
  | { kind: 'palette'; mode?: PaletteMode }
  | { kind: 'onboarding' }
  | { kind: 'confirmClose'; items: string[]; confirm(): void }
  | { kind: 'pasteConfirm'; text: string; lines: number; accept(): void }
  | { kind: 'profileEditor'; profileId: string | null; back?: boolean }
  | null;

export type MenuItem =
  | { type: 'item'; label: string; icon?: string; iconColor?: string; shortcut?: string; badge?: string; danger?: boolean; disabled?: boolean; checked?: boolean; onSelect(): void }
  | { type: 'sep' }
  | { type: 'label'; text: string }
  | { type: 'swatches'; value?: string | null; onPick(hex: string | null): void };

export interface MenuState { id: number; x: number; y: number; align: 'left' | 'right'; items: MenuItem[]; minWidth?: number }

export interface UiState { modal: ModalState; menu: MenuState | null; renamingTabId: string | null }

export const uiStore = createStore<UiState>({ modal: null, menu: null, renamingTabId: null });

let menuSeq = 0;
export function openMenu(o: { x: number; y: number; items: MenuItem[]; align?: 'left' | 'right'; minWidth?: number }): void {
  uiStore.set({ menu: { id: ++menuSeq, x: o.x, y: o.y, align: o.align ?? 'left', items: o.items, minWidth: o.minWidth } });
}
export function closeMenu(): void { if (uiStore.get().menu) uiStore.set({ menu: null }); }
export function openModal(m: NonNullable<ModalState>): void { closeMenu(); uiStore.set({ modal: m }); }
export function closeModal(): void { if (uiStore.get().modal) uiStore.set({ modal: null }); }
