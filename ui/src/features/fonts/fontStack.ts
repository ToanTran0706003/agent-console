import type { FontInfo } from "../../bindings/FontInfo";

export const BUNDLED = { terminal: "JetBrains Mono", ui: "Geist" } as const;
export type FontKind = keyof typeof BUNDLED;
const GENERIC = new Set(["monospace", "ui-monospace", "sans-serif", "serif", "system-ui", "ui-sans-serif"]);

export function fontStack(value: string, kind: FontKind): string {
  const names: string[] = [];
  const seen = new Set<string>();
  const bundled = kind === "ui" ? [BUNDLED.ui, "Inter"] : [BUNDLED.terminal];
  for (const part of [...value.split(","), ...bundled]) {
    const name = part.trim().replace(/^(["'])(.*)\1$/, "$2");
    const key = name.toLowerCase();
    if (name && !GENERIC.has(key) && !seen.has(key)) { names.push(JSON.stringify(name)); seen.add(key); }
  }
  return [...names, kind === "terminal" ? "monospace" : '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif'].join(", ");
}

export function rowHeightPx(charHeightPx: number, lineHeight: number): number {
  return Math.floor(Math.ceil(charHeightPx) * lineHeight);
}

const searchKey = (value: string) => value.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
export function groupFonts(fonts: FontInfo[], kind: FontKind, showAll: boolean, query: string): { full: FontInfo[]; missing: FontInfo[] } {
  const bundled: FontInfo = { family: BUNDLED[kind], monospace: kind === "terminal", vietnamese: true };
  const candidates = [bundled, ...fonts.filter(font => font.family.toLowerCase() !== bundled.family.toLowerCase())]
    .filter(font => (kind === "ui" || showAll || font.monospace) && searchKey(font.family).includes(searchKey(query)));
  const full = candidates.filter(font => font.vietnamese);
  full.sort((a, b) => a === bundled ? -1 : b === bundled ? 1 : a.family.localeCompare(b.family, undefined, { sensitivity: "base" }));
  const missing = candidates.filter(font => !font.vietnamese).sort((a, b) => a.family.localeCompare(b.family, undefined, { sensitivity: "base" }));
  return { full, missing };
}

let bundledFonts: Promise<void> | undefined;
export function preloadBundledFonts(): Promise<void> {
  return bundledFonts ??= Promise.resolve().then(() => Promise.all([document.fonts?.load('13px "JetBrains Mono"', "aĂẪ"), document.fonts?.load('13px "Geist"', "aĂẪ")])).then(() => {}, () => {});
}
