import type { ITerminalOptions } from '@xterm/xterm';
import type { Settings } from '../app/settingsSchema';
import { terminalFontStack } from './fonts';

/** Every xterm option driven by settings (theme and per-profile font size are handled separately). */
export function termOptionsFrom(s: Settings): ITerminalOptions {
  return {
    scrollback: s.scrollback,
    cursorBlink: s.cursorBlink,
    cursorStyle: s.cursorStyle,
    cursorWidth: 2,
    fontFamily: terminalFontStack(s.fontFamily),
    fontWeight: s.fontWeight,
    fontWeightBold: s.fontWeightBold,
    lineHeight: s.lineHeight,
    letterSpacing: s.letterSpacing,
    minimumContrastRatio: s.minimumContrast,
    drawBoldTextInBrightColors: s.drawBoldBright,
    scrollSensitivity: s.scrollSensitivity,
    // xterm 6 hard-wires Alt as the fast-scroll key; other modifiers are handled by TerminalView's wheel listener
    fastScrollSensitivity: s.fastScrollModifier === 'alt' ? s.fastScrollSensitivity : 1,
    wordSeparator: s.wordSeparators,
    macOptionIsMeta: s.altAsMeta,
    screenReaderMode: s.screenReaderMode,
  };
}

const LIGATURES = ['<=>', '===', '!==', '=>>', '-->', '<--', '==>', '<==', '...', '<->', '<|>', '</>', '|>', '<|', '=>', '->', '<-', '==', '!=', '>=', '<=', '::', ':=', '&&', '||', '++', '--', '//', '/*', '*/', '>>', '<<', '<>', '??', '?.', '..', '|=', '~>', '<~', '</', '/>', '##', '<!--'];
const LIGATURE_RE = new RegExp([...LIGATURES].sort((a, b) => b.length - a.length).map((l) => l.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')).join('|'), 'g');

/** Character joiner: groups programming sequences so the font's `calt` ligatures render (JetBrains Mono ships them). */
export function ligatureRanges(text: string): [number, number][] {
  const out: [number, number][] = [];
  LIGATURE_RE.lastIndex = 0;
  for (let m = LIGATURE_RE.exec(text); m; m = LIGATURE_RE.exec(text)) out.push([m.index, m.index + m[0].length]);
  return out;
}
