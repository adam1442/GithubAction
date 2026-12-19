import './app/hostEnv';
import { markOnce } from './app/perf';
markOnce('app-start');
import '@xterm/xterm/css/xterm.css';
import './styles/fonts.css';
import './styles/tokens.css';
import './styles/base.css';
import './styles/chrome.css';
import './styles/terminal.css';
import './styles/stage04.css';
import './styles/tabs.css';
import './styles/overlays.css';
import './styles/polish.css';
import './styles/git.css';
import './styles/stage06.css';
import './styles/desktop.css';
import './styles/window.css';
import './styles/fix02.css';
import './styles/fix03.css';
import { bootstrap } from './app/bootstrap';
import { DEBUG } from './app/debugFlag';
import { getBackend } from './backend';

async function main(): Promise<void> {
  // instrumentation must wrap timers/rAF before any app code registers one; absent from the normal startup path
  if (DEBUG) await import('./app/debug');
  await bootstrap();
}

main().catch((err: unknown) => {
  // never leave the (initially hidden) native window invisible when startup fails
  void getBackend().system.appReady?.();
  throw err;
});
