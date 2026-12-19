export const TERMINAL_FONT_FAMILY = "'JetBrains Mono Variable', 'Symbols Nerd Font Mono', 'Vazirmatn', ui-monospace, monospace";
const FALLBACK = TERMINAL_FONT_FAMILY;

/** User font (any installed family or a CSS list) in front of the bundled fallbacks (Nerd symbols + Vazirmatn for Persian). */
export function terminalFontStack(family: string): string {
  const f = family.trim();
  if (!f || f === 'JetBrains Mono') return TERMINAL_FONT_FAMILY;
  return `${f.includes(',') || f.includes("'") || f.includes('"') ? f : `'${f}'`}, ${FALLBACK}`;
}

/** Resolve every terminal font before xterm measures cell metrics (wrong metrics = blurry, misaligned grid). */
export async function loadTerminalFonts(size = 14): Promise<void> {
  // critical path: only the faces xterm measures. Nerd symbols (PUA only) and Persian faces load in the background;
  // `loadingdone` refreshes the texture atlas / RTL overlay when they arrive.
  const critical = [
    document.fonts.load(`400 ${size}px "JetBrains Mono Variable"`, 'Aa0'),
    document.fonts.load(`700 ${size}px "JetBrains Mono Variable"`, 'Aa0'),
    document.fonts.load('400 13px "Inter Variable"', 'Aa'),
  ];
  void document.fonts.load(`${size}px "Symbols Nerd Font Mono"`, '\ue0b0\uf07b\ue0a0').catch(() => []);
  void document.fonts.load(`${size}px "Vazirmatn"`, 'سلام۱۲۳').catch(() => []);
  await Promise.all(critical.map((p) => p.catch(() => [])));
}

const PERSIAN_FACES: Record<string, string> = {
  vazirmatn: "'Vazirmatn'",
  'vazir-code': "'Vazir Code', 'Vazirmatn'",
  system: "'Segoe UI', Tahoma, 'Noto Sans Arabic', 'Noto Naskh Arabic', 'Vazirmatn'",
};

/** Font stack of the RTL overlay: Latin monospace first (grid-compatible), then the chosen Persian face, then symbols. */
export function overlayFontStack(family: string, persian: string): string {
  const f = family.trim();
  const latin = !f || f === 'JetBrains Mono' ? "'JetBrains Mono Variable'" : f.includes(',') || f.includes("'") || f.includes('"') ? f : `'${f}'`;
  return `${latin}, ${PERSIAN_FACES[persian] ?? PERSIAN_FACES.vazirmatn}, 'Symbols Nerd Font Mono', ui-monospace, monospace`;
}
