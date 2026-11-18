// UI_AUDIT_4: what a Vietnamese user on Windows meets and the default look does not show: stacked marks (Ẫ, Ặ) under a
// clip, Windows high contrast, a larger chat size. These read the style sheets, so a rule that brings a problem back
// fails here with its file and selector.
import { expect, test } from "vitest";

const sheets = import.meta.glob("./**/*.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const uncommented = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");
/** Every innermost `selector { body }` of every sheet, inside @media and @container blocks too. */
const rules = Object.entries(sheets).flatMap(([file, css]) =>
  [...uncommented(css).matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({ at: `${file}: ${selector!.trim()}`, selector: selector!.trim(), body: body! })),
);
const forced = uncommented(sheets["./styles/base.css"]!).match(/@media \(forced-colors: active\) \{([\s\S]*?)\n\}/)?.[1] ?? "";

// S-GL-11
test("a line that ends in an ellipsis clips sideways only, so a capital's two marks (Ẫ) and the dot under a letter (Ặ) are never cut", () => {
  // a field clips its own text whatever its overflow; its box is checked below
  const ellipsis = rules.filter(r => /text-overflow:\s*ellipsis/.test(r.body) && !/\.input(?:\[[^\]]*\])*$/.test(r.selector));
  expect(ellipsis.length).toBeGreaterThan(40);
  expect(ellipsis.filter(r => !/overflow-x:\s*clip/.test(r.body) || /(?:^|[;\s])overflow:\s*hidden/.test(r.body)).map(r => r.at)).toEqual([]);
  // clip is not a scroll container, so a flex item would keep its min-content width and stop shrinking
  expect(ellipsis.filter(r => !/min-width:\s*0/.test(r.body)).map(r => r.at)).toEqual([]);
});

// S-GL-11
test("a clamp of several lines has to clip, so its box grows 3px up to hold the marks of a capital on its first line", () => {
  const clamps = rules.filter(r => /-webkit-line-clamp/.test(r.body));
  expect(clamps.length).toBeGreaterThan(0);
  expect(clamps.filter(r => !/margin-top:\s*-3px/.test(r.body) || !/padding-top:\s*3px/.test(r.body)).map(r => r.at)).toEqual([]);
});

// S-GL-11
test("a single-line field is sized by its line and padding: a fixed height clipped its text at the font's ascent, under the marks", () => {
  expect(rules.find(r => r.selector === ".input")?.body).toMatch(/height: auto; padding-block: calc\(\(var\(--h-md\) - 22px\) \/ 2\);/);
  // 16 px is still under the marks at 12 px; 18 px with 4 px padding keeps the 28 px box and the baseline
  expect(rules.find(r => r.selector === ".input.input-compact")?.body).toMatch(/height: auto; padding-block: calc\(\(var\(--h-field-compact\) - 20px\) \/ 2\); line-height: 18px;/);
});

// S-GL-11
test("chat lines grow with the chat size: at 20 px the marks of a capital clear the dot below in the line above", () => {
  const sized = rules.filter(r => /var\(--chat-(?:code-|activity-)?size/.test(r.body));
  expect(sized.length).toBeGreaterThan(5);
  // a fixed line height (line-height: 22px, or the 18px of font: 12px/18px) under a size the reader can change
  expect(sized.filter(r => /line-height:\s*\d+px|\)\/\d+px\s/.test(r.body)).map(r => r.at)).toEqual([]);
});

// S-GL-11
test("high contrast: every focus stop has an outline ring, a switch shows its state, a selection takes the system's colours", () => {
  // box-shadow rings are dropped in forced colours; an outline is kept, inside the box so no scroller cuts it
  expect(forced).toMatch(/:focus-visible \{ outline: 2px solid Highlight !important; outline-offset: -2px !important; \}/);
  expect(forced).toMatch(/\.switch-thumb \{ background: CanvasText; \}/);
  expect(forced).toMatch(/\.switch\[aria-checked="true"\] \{ border-color: Highlight; background: Highlight; \}/);
  // out of forcing: the system draws a canvas backplate behind forced text, which hid the text on the selection fill
  expect(forced).toMatch(/\[aria-selected="true"\][^{]*\{\s*forced-color-adjust: none;\s*background: SelectedItem !important;\s*color: SelectedItemText !important;/);
  // a hairline or a tile edge drawn as a fill is painted as the canvas, so it is a border
  expect(rules.filter(r => /(?:^|[;\s])height:\s*1px/.test(r.body) && /background/.test(r.body)).map(r => r.at)).toEqual([]);
});

// S-GL-11
test("high contrast: every dot or bar drawn in a status colour keeps that colour", () => {
  const marks = forced.match(/:is\(([^)]*)\) \{ forced-color-adjust: none; \}/)?.[1]?.split(",").map(s => s.trim()) ?? [];
  expect(marks).toEqual(expect.arrayContaining([".wst", ".usage-dot", ".fl-dot", ".gf .d", ".palette-status"]));
  // a status or agent colour as a fill (not the -bg or -border tint of a badge with text in it)
  const painted = rules.filter(r => /background(?:-color)?:\s*var\(--(?:status|agent)-(?![a-z-]*-(?:bg|border)\))[a-z-]+\)/.test(r.body));
  expect(painted.length).toBeGreaterThan(5);
  expect(painted.flatMap(r => r.selector.split(",").map(s => s.trim())).filter(s => !marks.some(m => s.startsWith(m)))).toEqual([]);
});
