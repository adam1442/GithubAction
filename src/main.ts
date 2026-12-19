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
import './styles/stage07.css';
import { bootstrap } from './app/bootstrap';
import { DEBUG } from './app/debugFlag';

async function main(): Promise<void> {
  // instrumentation must wrap timers/rAF before any app code registers one; absent from the normal startup path
  if (DEBUG) await import('./app/debug');
  await bootstrap();
}

void main();
