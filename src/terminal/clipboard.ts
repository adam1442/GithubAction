/** Paste / copy text hygiene shared by every clipboard path. */

/** Normalises line endings to `\n` and strips control characters that could inject escape sequences (keeps tab and newline). */
export function sanitizePaste(text: string): string {
  return text
    .replace(/\r\n?/g, '\n')
    // eslint-disable-next-line no-control-regex -- the whole point is removing C0/C1 controls
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/g, '');
}

export const lineCount = (text: string): number => text.replace(/\n+$/, '').split('\n').length;

export const trimTrailingSpaces = (text: string): string => text.replace(/[ \t]+$/gm, '');
