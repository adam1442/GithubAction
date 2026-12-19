// Runs scripts/smoke04.ts in jsdom. Build first:
//   npm i --no-save jsdom && npx esbuild scripts/smoke04.ts --bundle --format=esm --platform=node --outfile=/tmp/s04.mjs --loader:.css=empty --loader:.woff2=empty --define:import.meta.env.DEV=false
import { JSDOM } from 'jsdom';
const dom = new JSDOM('<!doctype html><html><body></body></html>', { pretendToBeVisual: true, url: 'http://localhost/' });
const w = dom.window;
w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
w.HTMLCanvasElement.prototype.getContext = () => null;
for (const k of ['window', 'document', 'navigator', 'requestAnimationFrame', 'cancelAnimationFrame', 'HTMLElement', 'Element', 'Node', 'getComputedStyle', 'MutationObserver', 'KeyboardEvent', 'MouseEvent', 'Event', 'DocumentFragment', 'WheelEvent']) {
  Object.defineProperty(globalThis, k, { value: k === 'window' ? w : w[k], configurable: true, writable: true });
}
Object.defineProperty(globalThis, 'navigator', { value: w.navigator, configurable: true });
await import('/tmp/s04.mjs');
process.exit(globalThis.__done ? 1 : 0);
