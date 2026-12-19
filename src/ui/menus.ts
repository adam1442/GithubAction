import { activateTabById, closeOtherTabs, closeTabById, closeTabsToRight, colorTabTo, duplicateTabById, moveTabBy, newTab, splitFocused, startRename } from '../app/actions';
import { shortcutOf } from '../app/keybindings';
import { runCommand } from '../app/commands';
import { paneLabel } from '../layout/labels';
import { findLeaf } from '../layout/paneTree';
import { appStore } from '../app/store';
import { openMenu, type MenuItem } from '../app/ui';
import { profileOrDefault, visibleProfiles } from '../app/profiles';
import type { Tab } from '../layout/workspace';

export function tabLabel(tab: Tab): string {
  const leaf = findLeaf(tab.root, tab.focusedPaneId);
  const profile = profileOrDefault(leaf?.profileId ?? '');
  return tab.customTitle ?? paneLabel(profile?.name ?? 'Terminal', leaf?.title);
}

export function tabIcon(tab: Tab): { icon: string; color: string } {
  const leaf = findLeaf(tab.root, tab.focusedPaneId);
  const p = profileOrDefault(leaf?.profileId ?? '');
  return { icon: tab.icon ?? p?.icon ?? 'terminal', color: p?.color ?? '' };
}

export function openColorMenu(tabId: string, x: number, y: number): void {
  const tab = appStore.get().workspace.tabs.find((t) => t.id === tabId);
  openMenu({ x, y, minWidth: 0, items: [{ type: 'label', text: 'Tab color' }, { type: 'swatches', value: tab?.color ?? null, onPick: (c) => colorTabTo(tabId, c) }] });
}

export function openTabContextMenu(tabId: string, x: number, y: number): void {
  const { tabs } = appStore.get().workspace;
  const i = tabs.findIndex((t) => t.id === tabId);
  if (i < 0) return;
  const items: MenuItem[] = [
    { type: 'item', label: 'Rename', icon: 'pencil', shortcut: shortcutOf('tab.rename'), onSelect: () => { activateTabById(tabId); startRename(tabId); } },
    { type: 'item', label: 'Change color…', icon: 'palette', onSelect: () => openColorMenu(tabId, x, y) },
    { type: 'item', label: 'Duplicate', icon: 'copy', shortcut: shortcutOf('tab.duplicate'), onSelect: () => duplicateTabById(tabId) },
    { type: 'sep' },
    { type: 'item', label: 'Split right', icon: 'columns', shortcut: shortcutOf('pane.splitRight'), onSelect: () => splitFocused('row', tabId) },
    { type: 'item', label: 'Split down', icon: 'rows', shortcut: shortcutOf('pane.splitDown'), onSelect: () => splitFocused('col', tabId) },
    { type: 'sep' },
    { type: 'item', label: 'Move left', icon: 'arrowLeft', shortcut: shortcutOf('tab.moveLeft'), disabled: i === 0, onSelect: () => moveTabBy(tabId, -1) },
    { type: 'item', label: 'Move right', icon: 'arrowRight', shortcut: shortcutOf('tab.moveRight'), disabled: i === tabs.length - 1, onSelect: () => moveTabBy(tabId, 1) },
    { type: 'sep' },
    { type: 'item', label: 'Close', icon: 'x', shortcut: shortcutOf('tab.close'), onSelect: () => closeTabById(tabId) },
    { type: 'item', label: 'Close others', disabled: tabs.length < 2, onSelect: () => closeOtherTabs(tabId) },
    { type: 'item', label: 'Close tabs to the right', disabled: i === tabs.length - 1, onSelect: () => closeTabsToRight(tabId) },
  ];
  openMenu({ x, y, items, minWidth: 232 });
}

export function openNewTabMenu(anchor: DOMRect): void {
  const { defaultProfileId } = appStore.get();
  const items: MenuItem[] = [{ type: 'label', text: 'New tab with profile' }];
  visibleProfiles().forEach((p, i) => {
    items.push({
      type: 'item', label: p.name, icon: p.icon ?? 'terminal', iconColor: p.color,
      badge: p.id === defaultProfileId ? 'default' : p.detected ? 'detected' : 'custom',
      shortcut: p.id === defaultProfileId ? shortcutOf('tab.new') : undefined,
      onSelect: () => newTab(p.id),
    });
    void i;
  });
  items.push(
    { type: 'sep' },
    { type: 'item', label: 'Manage profiles…', icon: 'sliders', onSelect: () => void runCommand('profiles.manage') },
    { type: 'item', label: 'Keyboard shortcuts', icon: 'keyboard', shortcut: shortcutOf('app.shortcuts'), onSelect: () => void runCommand('app.shortcuts') },
    { type: 'item', label: 'Settings…', icon: 'sliders', shortcut: shortcutOf('app.settings'), onSelect: () => void runCommand('app.settings') },
    { type: 'item', label: 'Command palette…', icon: 'command', shortcut: shortcutOf('app.commandPalette'), onSelect: () => void runCommand('app.commandPalette') },
  );
  openMenu({ x: anchor.left, y: anchor.bottom + 6, items, minWidth: 270 });
}

export function openTabListMenu(anchor: DOMRect): void {
  const { tabs, activeTabId } = appStore.get().workspace;
  const items: MenuItem[] = [{ type: 'label', text: `${tabs.length} tabs` }];
  tabs.forEach((t, i) => {
    const { icon, color } = tabIcon(t);
    items.push({ type: 'item', label: tabLabel(t), icon, iconColor: t.color ?? color, checked: t.id === activeTabId, shortcut: i < 9 ? `Ctrl+Shift+${i + 1}` : undefined, onSelect: () => activateTabById(t.id) });
  });
  openMenu({ x: anchor.right, y: anchor.bottom + 6, items, align: 'right', minWidth: 260 });
}
