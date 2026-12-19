import type { Backend } from '../backend/types';
import { toast } from '../ui/Toasts';
import { describeFlow, flowSnapshot } from '../terminal/flowStats';
import { activateIndex, activateRelative, closeFocusedPane, closeOtherTabs, closeTabById, closeTabsToRight, currentTab, duplicateTabById, equalizeActive, focusDirection, moveTabBy, newTab, resizeDirection, splitFocused, startRename, toggleFocusedZoom } from './actions';
import { registerCommand, type Command } from './commands';
import { getController } from './controller';
import { invalidateKeybindings } from './keybindings';
import { flushSettings, MAX_FONT, MIN_FONT, updateSettings } from './settings';
import { focusedLeaf, leafCwdInfo } from './spawnCwd';
import { appStore, defaultSettings } from './store';
import { openModal } from './ui';
import { visibleProfiles } from './profiles';
import type { Direction } from '../layout/paneTree';

const hasTab = () => !!currentTab();
const hasPanes = () => !!currentTab();
const term = () => getController().focusedTerminal();

/** Registers every user action. Each one shows up in the shortcuts overlay (and the palette, Stage 03). */
export function registerAppCommands(backend: Backend): void {
  const zoom = (delta: number) => {
    const cur = appStore.get().settings.fontSize;
    const next = delta === 0 ? defaultSettings.fontSize : Math.min(MAX_FONT, Math.max(MIN_FONT, cur + delta));
    updateSettings({ fontSize: next });
    toast(`Font size ${next}px`, 'info', { duration: 900 });
  };
  const toggleSetting = (key: 'vibrantAnsi', on: string, off: string) => {
    const v = !appStore.get().settings[key];
    updateSettings({ [key]: v });
    toast(v ? on : off, 'info', { duration: 1400 });
  };
  const toggle = (key: 'restoreScrollback' | 'showPaneTitles' | 'altDigitTabs', on: string, off: string) => {
    const v = !appStore.get().settings[key];
    updateSettings({ [key]: v });
    toast(v ? on : off, 'info', { duration: 1600 });
  };
  const dirCmds = (idPrefix: string, title: string, keys: string, run: (d: Direction) => void): Command[] =>
    (['left', 'right', 'up', 'down'] as const).map((d) => ({
      id: `${idPrefix}.${d}`, title: `${title} ${d}`, category: 'Panes', shortcuts: [`${keys}+Arrow${d[0].toUpperCase()}${d.slice(1)}`], when: hasPanes, run: () => run(d),
    }));

  const cmds: Command[] = [
    { id: 'terminal.copy', title: 'Copy selection', category: 'Terminal', shortcuts: ['Ctrl+Shift+C', 'Ctrl+Insert'], run: () => term()?.copySelection() },
    { id: 'terminal.paste', title: 'Paste', category: 'Terminal', shortcuts: ['Ctrl+Shift+V', 'Shift+Insert'], nativeKey: true, run: () => term()?.paste() },
    { id: 'terminal.clearBuffer', title: 'Clear scrollback', category: 'Terminal', shortcuts: ['Ctrl+Shift+K'], run: () => term()?.clearBuffer() },
    { id: 'terminal.zoomIn', title: 'Increase font size', category: 'Terminal', shortcuts: ['Ctrl+=', 'Ctrl+Plus'], run: () => zoom(1) },
    { id: 'terminal.zoomOut', title: 'Decrease font size', category: 'Terminal', shortcuts: ['Ctrl+-'], run: () => zoom(-1) },
    { id: 'terminal.zoomReset', title: 'Reset font size', category: 'Terminal', shortcuts: ['Ctrl+0'], run: () => zoom(0) },
    { id: 'terminal.selectAll', title: 'Select all', category: 'Terminal', shortcuts: ['Ctrl+Shift+A'], run: () => term()?.selectAll() },
    { id: 'terminal.reset', title: 'Reset terminal', category: 'Terminal', run: () => term()?.resetTerminal() },
    { id: 'find.open', title: 'Find in terminal…', category: 'Find', shortcuts: ['Ctrl+Shift+F'], run: () => term()?.openFind() },
    { id: 'find.openCtrlF', title: 'Find in terminal (Ctrl+F)', category: 'Find', shortcuts: ['Ctrl+F'], hidden: true, when: () => appStore.get().settings.ctrlFFind && !term()?.appCapturing(), run: () => term()?.openFind() },
    { id: 'find.searchSelection', title: 'Search selection', category: 'Find', when: () => !!term()?.term.hasSelection(), run: () => term()?.openFind() },
    { id: 'find.next', title: 'Find next', category: 'Find', shortcuts: ['F3'], when: () => !!term()?.findOpen, run: () => term()?.findStep('next') },
    { id: 'find.prev', title: 'Find previous', category: 'Find', shortcuts: ['Shift+F3'], when: () => !!term()?.findOpen, run: () => term()?.findStep('prev') },
    { id: 'rtl.cycle', title: 'Cycle RTL paragraph mode', category: 'Persian / RTL', shortcuts: ['Ctrl+Alt+R'], run: () => {
      const order = ['auto', 'rtl', 'ltr'] as const;
      const next = order[(order.indexOf(appStore.get().settings.rtlParagraph) + 1) % order.length];
      updateSettings({ rtlParagraph: next });
      toast(`RTL paragraph: ${next === 'auto' ? 'Auto (first strong letter)' : next === 'rtl' ? 'Force RTL for mostly-RTL rows' : 'Force LTR'}`, 'info', { duration: 1600 });
    } },
    { id: 'rtl.toggle', title: 'Toggle RTL text shaping', category: 'Persian / RTL', run: () => {
      const on = !appStore.get().settings.rtlShaping;
      updateSettings({ rtlShaping: on });
      toast(on ? 'RTL shaping on' : 'RTL shaping off (raw grid)', 'info', { duration: 1400 });
    } },
    { id: 'terminal.flowStats', title: 'Show PTY flow stats', category: 'Terminal', run: () => { void flowSnapshot().then((rows) => toast(describeFlow(rows), 'info', { duration: 12000 })); } },
    { id: 'terminal.restart', title: 'Restart shell in pane', category: 'Terminal', run: () => term()?.restart() },

    { id: 'tab.new', title: 'New tab', category: 'Tabs', shortcuts: ['Ctrl+Shift+T'], run: () => newTab() },
    { id: 'tab.newInProfileDir', title: 'New tab in profile start directory', category: 'Tabs', shortcuts: ['Ctrl+Shift+Alt+T'], run: () => newTab(undefined, undefined, { directory: 'profile' }) },
    { id: 'cwd.copy', title: 'Copy current directory', category: 'Terminal', shortcuts: ['Ctrl+Shift+Alt+C'], run: () => {
      const leaf = focusedLeaf();
      const info = leaf ? leafCwdInfo(leaf) : null;
      if (!info) { toast('This shell has not reported its directory yet', 'warn', { duration: 2200 }); return; }
      void backend.clipboard.writeText(info.path).then(() => toast('Directory copied', 'success', { duration: 1400 }), () => toast('Could not copy to the clipboard', 'warn'));
    } },
    { id: 'tab.close', title: 'Close tab', category: 'Tabs', shortcuts: ['Ctrl+F4'], when: hasTab, run: () => { const t = currentTab(); if (t) closeTabById(t.id); } },
    { id: 'tab.closeOthers', title: 'Close other tabs', category: 'Tabs', when: () => appStore.get().workspace.tabs.length > 1, run: () => { const t = currentTab(); if (t) closeOtherTabs(t.id); } },
    { id: 'tab.closeRight', title: 'Close tabs to the right', category: 'Tabs', when: hasTab, run: () => { const t = currentTab(); if (t) closeTabsToRight(t.id); } },
    { id: 'tab.duplicate', title: 'Duplicate tab', category: 'Tabs', shortcuts: ['Ctrl+Shift+D'], when: hasTab, run: () => { const t = currentTab(); if (t) duplicateTabById(t.id); } },
    { id: 'tab.rename', title: 'Rename tab', category: 'Tabs', shortcuts: ['F2'], when: hasTab, run: () => { const t = currentTab(); if (t) startRename(t.id); } },
    { id: 'tab.next', title: 'Next tab', category: 'Tabs', shortcuts: ['Ctrl+Tab', 'Ctrl+PageDown'], run: () => activateRelative(1) },
    { id: 'tab.prev', title: 'Previous tab', category: 'Tabs', shortcuts: ['Ctrl+Shift+Tab', 'Ctrl+PageUp'], run: () => activateRelative(-1) },
    { id: 'tab.moveLeft', title: 'Move tab left', category: 'Tabs', shortcuts: ['Ctrl+Shift+PageUp'], when: hasTab, run: () => { const t = currentTab(); if (t) moveTabBy(t.id, -1); } },
    { id: 'tab.moveRight', title: 'Move tab right', category: 'Tabs', shortcuts: ['Ctrl+Shift+PageDown'], when: hasTab, run: () => { const t = currentTab(); if (t) moveTabBy(t.id, 1); } },
    ...Array.from({ length: 9 }, (_, i): Command => ({
      id: `tab.goto.${i + 1}`, title: i === 8 ? 'Go to last tab' : `Go to tab ${i + 1}`, category: 'Tabs', shortcuts: [`Ctrl+Shift+${i + 1}`], run: () => activateIndex(i + 1),
    })),
    ...Array.from({ length: 9 }, (_, i): Command => ({
      id: `tab.gotoAlt.${i + 1}`, title: `Go to tab ${i + 1} (Alt)`, category: 'Tabs', shortcuts: [`Alt+${i + 1}`], when: () => appStore.get().settings.altDigitTabs, run: () => activateIndex(i + 1),
    })),

    { id: 'pane.splitRight', title: 'Split pane right', category: 'Panes', shortcuts: ['Alt+Shift+Plus'], when: hasPanes, run: () => splitFocused('row') },
    { id: 'pane.splitDown', title: 'Split pane down', category: 'Panes', shortcuts: ['Alt+Shift+Minus'], when: hasPanes, run: () => splitFocused('col') },
    { id: 'pane.splitAuto', title: 'Split pane (auto direction)', category: 'Panes', shortcuts: ['Alt+Shift+D'], when: hasPanes, run: () => splitFocused('auto') },
    { id: 'pane.close', title: 'Close pane', category: 'Panes', shortcuts: ['Ctrl+Shift+W'], when: hasPanes, run: closeFocusedPane },
    { id: 'pane.zoom', title: 'Zoom / unzoom pane', category: 'Panes', shortcuts: ['Ctrl+Shift+Z'], when: hasPanes, run: toggleFocusedZoom },
    { id: 'pane.equalize', title: 'Equalize pane sizes', category: 'Panes', shortcuts: ['Alt+Shift+E'], when: hasPanes, run: equalizeActive },
    ...dirCmds('pane.focus', 'Focus pane', 'Alt', focusDirection),
    ...dirCmds('pane.resize', 'Resize pane', 'Alt+Shift', resizeDirection),
    { id: 'view.togglePaneTitles', title: 'Toggle pane title bars', category: 'View', run: () => toggle('showPaneTitles', 'Pane title bars on', 'Pane title bars off') },

    { id: 'profiles.manage', title: 'Manage profiles…', category: 'Profiles', run: () => openModal({ kind: 'profiles' }) },
    { id: 'profiles.new', title: 'New custom profile…', category: 'Profiles', run: () => openModal({ kind: 'profileEditor', profileId: null }) },
    ...Array.from({ length: 9 }, (_, i): Command => ({
      id: `profiles.open.${i + 1}`, title: `New tab with profile ${i + 1}`, category: 'Profiles', when: () => !!visibleProfiles()[i], run: () => { const p = visibleProfiles()[i]; if (p) newTab(p.id); },
    })),

    { id: 'session.toggleRestore', title: 'Toggle: restore previous session on startup', category: 'Session', run: () => {
      const restore = appStore.get().settings.startupMode !== 'restore';
      updateSettings({ startupMode: restore ? 'restore' : 'clean' });
      flushSettings();
      toast(restore ? 'Session will be restored on startup' : 'Startup will open a clean session', 'info', { duration: 1600 });
    } },
    { id: 'session.toggleScrollback', title: 'Restore scrollback (last 500 lines)', category: 'Session', run: () => toggle('restoreScrollback', 'Scrollback will be restored too', 'Scrollback is not restored') },
    { id: 'session.toggleAltTabs', title: 'Switch tabs with Alt+1…9', category: 'Session', run: () => toggle('altDigitTabs', 'Alt+1…9 switches tabs', 'Alt+1…9 goes to the terminal') },

    { id: 'app.shortcuts', title: 'Keyboard shortcuts', category: 'App', shortcuts: ['F1', 'Ctrl+Shift+/'], run: () => openModal({ kind: 'shortcuts' }) },
    { id: 'app.settings', title: 'Settings…', category: 'App', shortcuts: ['Ctrl+,'], run: () => openModal({ kind: 'settings' }) },
    { id: 'settings.themes', title: 'Browse themes…', category: 'Appearance', run: () => openModal({ kind: 'settings', section: 'themes' }) },
    { id: 'settings.keybindings', title: 'Edit keyboard shortcuts…', category: 'App', run: () => openModal({ kind: 'settings', section: 'keybindings' }) },
    { id: 'theme.switch', title: 'Switch theme…', category: 'Appearance', run: () => openModal({ kind: 'palette', mode: 'themes' }) },
    { id: 'view.toggleVibrant', title: 'Toggle vibrant ANSI colours', category: 'Appearance', run: () => toggleSetting('vibrantAnsi', 'Vibrant ANSI on', 'Vibrant ANSI off') },
    { id: 'view.toggleHighlighter', title: 'Toggle colourful output', category: 'Appearance', run: () => { const hl = appStore.get().settings.highlight; updateSettings({ highlight: { ...hl, enabled: !hl.enabled } }); toast(hl.enabled ? 'Colourful output off' : 'Colourful output on', 'info', { duration: 1400 }); } },
    { id: 'view.cycleEffects', title: 'Cycle effects level', category: 'Appearance', run: () => { const order = ['full', 'balanced', 'minimal', 'auto'] as const; const cur = appStore.get().settings.effects; const next = order[(order.indexOf(cur) + 1) % order.length]; updateSettings({ effects: next }); toast(`Effects: ${next}`, 'info', { duration: 1400 }); } },
    { id: 'palette.tabs', title: 'Go to tab or pane…', category: 'App', run: () => openModal({ kind: 'palette', mode: 'tabs' }) },
    { id: 'palette.profiles', title: 'Open profile in new tab…', category: 'App', run: () => openModal({ kind: 'palette', mode: 'profiles' }) },
    { id: 'palette.settings', title: 'Search settings…', category: 'App', run: () => openModal({ kind: 'palette', mode: 'settings' }) },
    { id: 'palette.help', title: 'Command palette help', category: 'App', run: () => openModal({ kind: 'palette', mode: 'help' }) },
    { id: 'app.commandPalette', title: 'Command palette…', category: 'App', shortcuts: ['Ctrl+Shift+P'], run: () => openModal({ kind: 'palette', mode: 'commands' }) },

    { id: 'window.toggleMaximize', title: 'Toggle maximize', category: 'Window', shortcuts: ['F11'], run: () => backend.window.toggleMaximize() },
    { id: 'window.minimize', title: 'Minimize window', category: 'Window', run: () => backend.window.minimize() },
    { id: 'window.close', title: 'Close window', category: 'Window', run: () => backend.window.close() },
  ];
  cmds.forEach(registerCommand);
  invalidateKeybindings();
}
