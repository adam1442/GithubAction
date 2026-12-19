import { closeModal } from '../app/ui';
import { updateSettings } from '../app/settings';
import { appStore } from '../app/store';
import { allThemes } from '../theme/themeStore';
import { Icon } from './icons';
import { useStore } from './hooks';
import { LogoMark } from './Logo';
import { Modal } from './Modal';
import { ExplorerHint } from './settings/ExplorerRow';
import { Segmented, Stepper } from './settings/controls';
import { closeTopPopover } from './settings/Popover';
import { pickTheme, ThemeGrid } from './settings/ThemePicker';

/** First-run welcome: theme (live preview), font size, effects level. Shown once. */
export function Onboarding() {
  const s = useStore(appStore, (st) => st.settings);
  const finish = (): void => { updateSettings({ onboarded: true }); closeModal(); };
  return (
    <Modal bare title="Welcome to Kekenik Terminal" width="min(820px, 94vw)" className="is-onboarding" onClose={() => { if (!closeTopPopover()) finish(); }}>
      <div class="ob">
        <header class="ob-hero">
          <LogoMark size={46} />
          <div>
            <h2>Welcome to <span class="ob-grad">Kekenik</span></h2>
            <p>Three quick choices. Hover a theme to preview it live — everything can be changed later in Settings.</p>
          </div>
        </header>
        <section class="ob-block">
          <h3><span>1</span> Pick a theme</h3>
          <ThemeGrid compact themes={allThemes()} selectedId={s.themeId} onPick={pickTheme} label="Themes" />
        </section>
        <div class="ob-row">
          <section class="ob-block">
            <h3><span>2</span> Text size</h3>
            <Stepper label="Font size" value={s.fontSize} min={9} max={28} unit="px" onChange={(v) => updateSettings({ fontSize: v })} />
          </section>
          <section class="ob-block">
            <h3><span>3</span> Effects</h3>
            <Segmented label="Effects level" value={s.effects} onChange={(v) => updateSettings({ effects: v })}
              options={[{ value: 'full', label: 'Full' }, { value: 'balanced', label: 'Balanced' }, { value: 'minimal', label: 'Minimal' }, { value: 'auto', label: 'Auto' }]} />
          </section>
        </div>
        <ExplorerHint />
        <footer class="ob-foot">
          <span class="foot-hint">Tip: <kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>P</kbd> opens the command palette.</span>
          <span class="foot-spacer" />
          <button type="button" class="btn-primary" data-autofocus onClick={finish}><Icon name="rocket" size={15} stroke={2} /> Let’s go</button>
        </footer>
      </div>
    </Modal>
  );
}
