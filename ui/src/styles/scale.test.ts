// Consistency contract C3 (docs/design/DESIGN_SYSTEM.md §0.1): a stylesheet that says `/* @scale-checked */` may only use
// values from the design scale. A package adds the marker to each CSS file it migrates; P9 makes it apply to every file.
import { describe, expect, it } from "vitest";

// Every stylesheet under src/, as text (vite.config: `?raw` CSS is kept in tests).
const SHEETS = import.meta.glob("../**/*.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const MARKER = "@scale-checked";

const FONT_SIZES = new Set(["10px", "11px", "12px", "12.5px", "13px", "14px", "15px", "18px", "20px"]);
const LINE_HEIGHTS = new Set(["14px", "16px", "17px", "18px", "20px", "21px", "22px", "28px", "1", "normal"]);
const RADII = new Set(["0", "2px", "4px", "6px", "8px", "10px", "12px", "14px", "999px", "9999px", "50%", "inherit"]);
const ok = (v: string) => v.startsWith("var(") || v === "inherit" || v === "initial" || v === "unset";
/** S-GL-11: a chat line grows with the reader's chat size, `calc(var(--chat-…size, Apx) + Bpx)`, and A + B is on the scale. */
const chatLine = (v: string) => {
  const m = /^calc\(var\(--chat-[a-z-]*size, (\d+(?:\.\d+)?)px\) \+ (\d+(?:\.\d+)?)px\)$/.exec(v);
  return !!m && LINE_HEIGHTS.has(`${Number(m[1]) + Number(m[2])}px`);
};

/** Every `property: value` of a stylesheet, comments removed, with its line. */
function declarations(text: string): { prop: string; value: string; line: number; selector: string }[] {
  const clean = text.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, " "));
  const out: { prop: string; value: string; line: number; selector: string }[] = [];
  const re = /([a-z-]+)\s*:\s*([^;{}]+);/g;
  for (let m = re.exec(clean); m; m = re.exec(clean)) {
    const start = clean.lastIndexOf("{", m.index);
    const selector = clean.slice(clean.lastIndexOf("}", start) + 1, start).trim();
    out.push({ prop: m[1] ?? "", value: (m[2] ?? "").trim(), line: clean.slice(0, m.index).split("\n").length, selector });
  }
  return out;
}

/** Why a declaration breaks the scale, or null. Custom properties (tokens) are the scale itself and are not checked. */
export function violation(prop: string, value: string): string | null {
  if (prop.startsWith("--")) return null;
  const v = value.replace(/\s*!important$/, "");
  if (/#[0-9a-f]{3,8}\b|\brgba?\(|\bhsla?\(/i.test(v)) return "raw colour: use a token";
  if (prop === "font-size" && !ok(v) && !FONT_SIZES.has(v)) return "font-size off the §4 scale";
  if (prop === "line-height" && !ok(v) && !LINE_HEIGHTS.has(v) && !chatLine(v)) return "line-height off the §4 scale";
  if (prop === "border-radius" && !v.split(/\s+/).every((p) => ok(p) || RADII.has(p))) return "radius off the §5 scale";
  if (prop === "z-index" && !ok(v) && !["0", "1", "-1", "auto"].includes(v)) return "z-index: use a --z-* token";
  if (/^(margin|padding|gap|row-gap|column-gap)(-|$)/.test(prop)) {
    for (const px of v.match(/-?\d+(\.\d+)?px/g) ?? []) {
      const n = Math.abs(parseFloat(px));
      if (n > 3 && n % 2 !== 0) return `spacing ${px} off the 2 px grid (the reference app's Tailwind half steps)`;
    }
  }
  return null;
}

// Only these declarations in the approved look v2 tab strip depart from the scale.
const tabStripExceptions = new Set([
  'body[data-ui="next"] .tab:hover { background: rgba(255,255,255,.06)',
  'body[data-ui="next"] .tab[data-active="true"] { background: rgba(255,255,255,.05)',
  'body[data-ui="next"] .pane[data-focused="true"] .tab[data-active="true"] { box-shadow: inset 0 0 0 1px rgba(255,255,255,.05)',
  'body[data-ui="next"] .tab-action { border-radius: 5px',
]);

function scaleErrors(name: string, text: string): string[] {
  return declarations(text)
    .filter(d => !(name === "next/Chat.css" && d.selector === 'body[data-ui="next"] .chat .md :not(pre) > code' &&
      d.prop === "border-radius" && d.value === "5px") &&
      !(name === "next/Board.css" && d.selector === 'body[data-ui="next"] .board-tail' && d.prop === "font-size" && d.value === "11.5px"))
    .map(d => ({ ...d, why: violation(d.prop, d.value) }))
    .filter(d => d.why && !(name === "next/frame.css" && tabStripExceptions.has(`${d.selector} { ${d.prop}: ${d.value}`)))
    .map(d => `${d.line}: ${d.prop}: ${d.value} — ${d.why}`);
}
describe("design scale (C3)", () => {
  it("accounts.css participates in the migrated stylesheet checks", () => {
    expect(SHEETS["../features/accounts/accounts.css"]?.split("\n")[0]).toBe(`/* ${MARKER} */`);
  });

  it("results-grid.css participates in the migrated stylesheet checks", () => {
    expect(SHEETS["../features/db/grid/results-grid.css"]?.split("\n")[0]).toBe(`/* ${MARKER} */`);
  });

  it("the DB query workspace participates in the migrated stylesheet checks", () => {
    expect(SHEETS["../features/db/db.css"]?.split("\n")[0]).toBe(`/* ${MARKER} */`);
  });

  it("the checker rejects off-scale values and accepts tokens", () => {
    expect(violation("color", "#fff")).toMatch(/colour/);
    expect(violation("font-size", "13.5px")).toMatch(/font-size/);
    expect(violation("border-radius", "7px")).toMatch(/radius/);
    expect(violation("padding", "0 5px")).toMatch(/grid/);
    expect(violation("z-index", "50")).toMatch(/z-index/);
    expect(violation("line-height", "calc(var(--chat-size, 14px) + 8px)")).toBeNull();
    expect(violation("line-height", "calc(var(--chat-size, 14px) + 9px)")).toMatch(/line-height/);
    expect(violation("padding", "2px 8px")).toBeNull();
    expect(violation("font-size", "var(--text-sm)")).toBeNull();
    expect(violation("--card", "#ffffff")).toBeNull();
  });

  it("allows the 5 px inline code radius only in the next chat", () => {
    const css = 'body[data-ui="next"] .chat .md :not(pre) > code { border-radius: 5px; }';
    expect(scaleErrors("next/Chat.css", css)).toEqual([]);
    expect(scaleErrors("next/Chat.css", ".another { border-radius: 5px; }")).toHaveLength(1);
    expect(scaleErrors("another.css", css)).toHaveLength(1);
  });
  const checked = Object.entries(SHEETS).filter(([, text]) => text.includes(MARKER));
  it.each(checked.map(([path, text]) => [path.replace(/^\.\.\//, ""), text]))("%s uses only scale values", (name, text) => {
    expect(scaleErrors(name, text)).toEqual([]);
  });
});

// P9b: every stylesheet is on the scale now (tokens.css defines it, fonts.css is @font-face only)
it("every stylesheet carries the scale marker", () => {
  const missing = Object.entries(SHEETS).filter(([file, text]) => !/\/(tokens|fonts)\.css$/.test(file) && !text.includes(MARKER)).map(([file]) => file);
  expect(missing).toEqual([]);
});
