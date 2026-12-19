/** Pure helpers for the PowerShell WinGet-module crash recovery and the styled "session ended" line. */

/** 0xE0434352 = unhandled CLR exception, as reported by the backend (signed 32-bit). */
export const CLR_CRASH_CODE = -532462766;
/** Only a shell that dies this soon after start is considered "crashed at startup". */
export const GUARD_WINDOW_MS = 20_000;
const TAIL_CHARS = 4096;
const SIGNATURE = /Microsoft\.WinGet\.CommandNotFound|Failed to create instance/i;

export function isPowerShell(profile: { kind: string; command: string }): boolean {
  if (profile.kind === 'pwsh' || profile.kind === 'powershell') return true;
  const stem = (profile.command.split(/[\\/]/).pop() ?? '').toLowerCase().replace(/\.exe$/, '');
  return stem === 'pwsh' || stem === 'powershell';
}

/** Last ~4 KB of decoded output of a young session (decoding stops after the guard window → zero cost afterwards). */
export class OutputTail {
  private buf = '';
  private readonly decoder = new TextDecoder('utf-8', { fatal: false });

  push(chunk: Uint8Array, uptimeMs: number): void {
    if (uptimeMs > GUARD_WINDOW_MS) return;
    this.buf += this.decoder.decode(chunk, { stream: true });
    if (this.buf.length > TAIL_CHARS * 2) this.buf = this.buf.slice(-TAIL_CHARS);
  }

  text(): string {
    return this.buf.slice(-TAIL_CHARS);
  }
}

export function isWinGetCrash(code: number | null, tail: string, uptimeMs: number): boolean {
  if (uptimeMs > GUARD_WINDOW_MS || code === 0) return false;
  return code === CLR_CRASH_CODE || code === 0xe0434352 || SIGNATURE.test(tail);
}

export function formatExitCode(code: number): string {
  return code < 0 ? `0x${(code >>> 0).toString(16).toUpperCase().padStart(8, '0')}` : String(code);
}

/** Dim rule with the exit code and the restart hint, written into the terminal when the process ends. */
export function exitLine(code: number | null): string {
  const dim = '\x1b[2m';
  const bold = '\x1b[1m';
  const reset = '\x1b[0m';
  const detail = code === null ? '' : ` · exit code ${formatExitCode(code)}`;
  return `\r\n${dim}── ${reset}${bold}Session ended${reset}${dim}${detail} · press ${reset}${bold}Enter${reset}${dim} to restart ──${reset}\r\n`;
}

/** RFC 4122 v4 id used as `WT_SESSION` (stable for the lifetime of a pane, across restarts of its shell). */
export function newSessionId(): string {
  if (typeof crypto.randomUUID === 'function') return crypto.randomUUID();
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = Array.from(b, (x) => x.toString(16).padStart(2, '0'));
  return `${h.slice(0, 4).join('')}-${h.slice(4, 6).join('')}-${h.slice(6, 8).join('')}-${h.slice(8, 10).join('')}-${h.slice(10).join('')}`;
}
