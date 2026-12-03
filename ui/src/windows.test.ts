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

// S-SE-6, S-GL-11: 64px padding minus the 8px inset leaves a 56px hint budget.
test("Settings search hint stays inside the input padding with end ellipsis", () => {
  const hint = rules.find(r => r.selector === ".settings-search > .kbd")?.body ?? "";
  for (const declaration of [/max-width:\s*56px/, /display:\s*block/, /text-overflow:\s*ellipsis/, /overflow-x:\s*clip/, /min-width:\s*0/, /white-space:\s*nowrap/]) expect(hint).toMatch(declaration);
});

// S-SE-6
test("shortcut policy wraps below its label before squeezing option padding", () => {
  const sheet = sheets["./features/settings/panes/shortcuts/shortcuts.css"]!;
  expect(sheet).toMatch(/\.shortcuts-pane \.settings-field\s*\{[^}]*flex-wrap:\s*wrap/);
  expect(sheet).toMatch(/\.shortcuts-pane \.settings-label\s*\{[^}]*flex-basis:\s*240px/);
  expect(sheet).toMatch(/\.shortcuts-pane \.settings-control\s*\{[^}]*max-width:\s*100%/);
  const control = rules.find(r => r.selector === ".shortcuts-pane .settings-control")!.body;
  expect(control).not.toMatch(/(?:^|[;\s])(?:width|flex|flex-basis)\s*:/);
  expect(sheet).toMatch(/\.shortcuts-pane \.settings-control > \.settings-segmented\s*\{[^}]*width:\s*max-content/);
  expect(sheet).toMatch(/\.shortcuts-pane \.settings-segmented > button\s*\{[^}]*flex:\s*1 0 auto/);
});

// S-SE-6
test("selected settings segments retain their fill on hover and press", () => {
  const selected = rules.find(r => r.selector.startsWith(".segmented > button:is(") && r.selector.includes('[aria-checked="true"]'))!;
  expect(selected.body).toMatch(/background:\s*var\(--segment-on\)/);
  const host = document.createElement("div");
  host.className = "settings-segmented segmented";
  host.innerHTML = '<button class="btn btn-ghost btn-sm" aria-checked="true"></button>';
  document.body.append(host);
  try {
    const button = host.querySelector("button")!;
    const states = rules.flatMap(rule => rule.selector.split(/,(?![^()]*\))/).map(selector => ({ rule, selector: selector.trim() })))
      .filter(({ selector }) => /:(hover|active)/.test(selector) && button.matches(selector.replace(/:(hover|active)/g, "")));
    expect(states.length).toBeGreaterThanOrEqual(4);
    for (const { rule, selector } of states) {
      // The selected rule is 0,2,1; these matching state rules are 0,2,0 or 0,2,1.
      expect(selector, rule.at).toMatch(/^(?:\.btn(?:-ghost)?|\.segmented > button):(?:hover|active)$/);
      expect(rule.body, rule.at).not.toContain("!important");
      if (selector.startsWith(".segmented")) expect(rules.indexOf(rule), rule.at).toBeLessThan(rules.indexOf(selected));
    }
  } finally { host.remove(); }
});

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
  expect(rules.find(r => r.selector === ".input")?.body).toMatch(/height: auto; padding-block: calc\(\(var\(--h-field\) - 22px\) \/ 2\);/);
  // 16 px is still under the marks at 12 px; 18 px with 4 px padding keeps the 28 px box and the baseline
  expect(rules.find(r => r.selector === ".input.input-compact")?.body).toMatch(/height: auto; padding-block: calc\(\(var\(--h-field-compact\) - 20px\) \/ 2\); line-height: 18px;/);
  const reply = rules.find(r => r.selector === ".gp-reply-line")?.body ?? "";
  expect(reply).toMatch(/height:\s*auto/);
  expect(reply).toMatch(/padding-block:\s*calc\(\(var\(--h-field-compact\) - 20px\) \/ 2\)/);
  expect(reply).toMatch(/font:\s*400 12px\/18px var\(--font-sans\)/);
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
test("high contrast: a vertical hairline is a border too, so the divider in the Settings header is not a 1 px wide fill", () => {
  // the twin of the height check above: a fill as wide as a hairline is painted as the canvas and vanishes
  expect(rules.filter(r => /(?:^|[;\s])width:\s*1px/.test(r.body) && /background/.test(r.body)).map(r => r.at)).toEqual([]);
  // the divider between "Close settings" and the window buttons is the border the system keeps
  const divider = rules.find(r => r.selector === ".settings-header-sep")?.body ?? "";
  expect(divider).toMatch(/(?:^|[;\s])width:\s*0[;\s]/);
  expect(divider).toMatch(/border-left:\s*1px solid var\(--border\)/);
  expect(divider).not.toMatch(/background/);
});

// S-GL-11
test("high contrast: a project's tile on the current Settings row takes the row's selection fill, so its letter stays readable", () => {
  // base.css paints the current row in SelectedItem and takes it out of forced colours, and its text in SelectedItemText:
  // the tile would keep its own tint under that text, so in forced colours it drops the tint and keeps a border
  const block = uncommented(sheets["./features/settings/settings.css"]!).match(/@media \(forced-colors: active\) \{([\s\S]*?)\n\}/)?.[1] ?? "";
  expect(block).toMatch(/\.settings-nav-item\[aria-current="page"\] > \.mono \{[^}]*background:\s*transparent;[^}]*border-color:\s*currentColor;/);
});

// S-GL-11
test("high contrast: every dot or bar drawn in a status colour keeps that colour", () => {
  const marks = forced.match(/:is\(([^)]*)\) \{ forced-color-adjust: none; \}/)?.[1]?.split(",").map(s => s.trim()) ?? [];
  expect(marks).toEqual(expect.arrayContaining([".usage-dot", ".fl-dot", ".gf .d"]));
  // a status or agent colour as a fill (not the -bg or -border tint of a badge with text in it)
  const painted = rules.filter(r => /background(?:-color)?:\s*var\(--(?:status|agent)-(?![a-z-]*-(?:bg|border)\))[a-z-]+\)/.test(r.body));
  // Split-view pills are monochrome now; keep every remaining coloured feature and its protection.
  expect(painted.map(r => r.selector)).toEqual(expect.arrayContaining([
    ".fl-dot", ".sd.ok", ".provider-track i.warn, .provider-track i.bad", ".ub i", ".ub i.warn",
  ]));
  expect(painted.flatMap(r => r.selector.split(",").map(s => s.trim())).filter(s => !marks.some(m => s.startsWith(m)))).toEqual([]);
});
