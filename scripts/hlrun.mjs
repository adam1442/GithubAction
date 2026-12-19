// Runs the bundled highlighter check inside jsdom. Build: npx esbuild scripts/hlsmoke.ts --bundle --format=esm --platform=node --outfile=/tmp/hl.mjs --loader:.css=empty
import { JSDOM } from 'jsdom';
const dom = new JSDOM('<!doctype html><html><body></body></html>', { pretendToBeVisual: true, url: 'http://localhost/' });
const w = dom.window;
w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
w.HTMLCanvasElement.prototype.getContext = () => null;
for (const k of ['window', 'document', 'navigator', 'requestAnimationFrame', 'cancelAnimationFrame', 'HTMLElement', 'Element', 'Node', 'getComputedStyle', 'MutationObserver', 'KeyboardEvent', 'MouseEvent', 'Event']) {
  Object.defineProperty(globalThis, k, { value: k === 'window' ? w : w[k], configurable: true, writable: true });
}
Object.defineProperty(globalThis, 'navigator', { value: w.navigator, configurable: true });
await import('/tmp/hl.mjs');
