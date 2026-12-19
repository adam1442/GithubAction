import type { Backend } from '../backend/types';
import { appStore } from '../app/store';
import { newTab } from '../app/actions';
import { shortcutOf, formatShortcut } from '../app/keybindings';
import { Icon } from './icons';
import { useStore } from './hooks';
import { LogoMark } from './Logo';
import { openNewTabMenu } from './menus';
import { TabStrip } from './TabStrip';

export function Titlebar({ backend }: { backend: Backend }) {
  const maximized = useStore(appStore, (s) => s.maximized);
  const onDoubleClick = (e: MouseEvent) => {
    // the Tauri runtime already maximises on a drag-region double click; only the simulated window needs this
    if (backend.kind === 'mock' && (e.target as HTMLElement).hasAttribute('data-tauri-drag-region')) void backend.window.toggleMaximize();
  };
  return (
    <header class="titlebar" data-tauri-drag-region onDblClick={onDoubleClick}>
      <div class="tb-brand" data-tauri-drag-region>
        <LogoMark size={20} class="tb-logo" />
      </div>
      <TabStrip />
      <div class="tb-new">
        <button class="icon-btn" data-tip={`New tab · ${formatShortcut(shortcutOf('tab.new') ?? 'Ctrl+Shift+T')}`} aria-label="New tab" onClick={() => newTab()}>
          <Icon name="plus" size={16} />
        </button>
        <button class="icon-btn is-chevron" data-tip="Profiles" aria-label="Open profile menu" aria-haspopup="menu" onClick={(e) => openNewTabMenu((e.currentTarget as HTMLElement).getBoundingClientRect())}>
          <Icon name="chevronDown" size={14} />
        </button>
      </div>
      <div class="tb-drag" data-tauri-drag-region />
      <div class="win-controls">
        <button class="win-btn" aria-label="Minimize" onClick={() => void backend.window.minimize()}><Icon name="winMin" size={16} stroke={1} /></button>
        <button class="win-btn" aria-label={maximized ? 'Restore' : 'Maximize'} onClick={() => void backend.window.toggleMaximize()}>
          <Icon name={maximized ? 'winRestore' : 'winMax'} size={16} stroke={1} />
        </button>
        <button class="win-btn is-close" aria-label="Close" onClick={() => void backend.window.close()}><Icon name="winClose" size={16} stroke={1} /></button>
      </div>
    </header>
  );
}
