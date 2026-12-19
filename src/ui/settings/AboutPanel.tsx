import { appStore } from '../../app/store';
import { getController } from '../../app/controller';
import { LogoMark } from '../Logo';
import { useStore } from '../hooks';

export const APP_VERSION = '0.4.0';
const CREDITS: [string, string][] = [
  ['xterm.js', 'Terminal engine and WebGL renderer'], ['Preact', 'Interface runtime'], ['Vite', 'Build tooling'],
  ['JetBrains Mono', 'Default terminal font (OFL)'], ['Inter', 'Interface font (OFL)'], ['Vazirmatn', 'Persian / Arabic glyphs (OFL)'], ['Nerd Fonts Symbols', 'Powerline & icon glyphs (MIT)'],
];

function platform(): string {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  return nav.userAgentData?.platform || navigator.platform || 'Unknown';
}

export function AboutPanel() {
  const kind = useStore(appStore, (s) => s.backendKind);
  const open = (url: string): void => { void getController().backend.system.openExternal(url); };
  return (
    <div class="about">
      <div class="about-hero">
        <LogoMark size={64} />
        <div>
          <h2>Kekenik Terminal</h2>
          <p>Beautiful. Fast. Yours.</p>
        </div>
      </div>
      <dl class="about-meta">
        <div><dt>Version</dt><dd>{APP_VERSION}</dd></div>
        <div><dt>Backend</dt><dd>{kind === 'mock' ? 'Mock (web preview, simulated shell)' : 'Tauri (native)'}</dd></div>
        <div><dt>Platform</dt><dd>{platform()}</dd></div>
        <div><dt>Renderer</dt><dd>xterm.js · WebGL with DOM fallback</dd></div>
      </dl>
      <div class="about-links">
        <button type="button" class="btn-ghost is-sm" onClick={() => open('https://xtermjs.org')}>xterm.js</button>
        <button type="button" class="btn-ghost is-sm" onClick={() => open('https://preactjs.com')}>Preact</button>
        <button type="button" class="btn-ghost is-sm" onClick={() => open('https://github.com/microsoft/terminal/tree/main/schemas')}>Windows Terminal schemes</button>
      </div>
      <h3 class="about-sub">Built with</h3>
      <ul class="about-credits">{CREDITS.map(([n, d]) => <li key={n}><b>{n}</b><span>{d}</span></li>)}</ul>
    </div>
  );
}
