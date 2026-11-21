import { screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import App from "../../app/App";
import titlebar from "../../app/titlebar.css?raw";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import sidebar from "../sidebar/sidebar.css?raw";
import statusbar from "../statusbar/statusbar.css?raw";
import background from "./background.css?raw";

const BARS = [".titlebar", ".sidebar", ".statusbar"];
const PLATE = "var(--bg-panel-shell)";
const BASE = [titlebar, sidebar, statusbar];

const withoutComments = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");
/** The rules a sheet applies always: what sits in an `@media` block (high contrast, reduced transparency) is left out. */
const always = (css: string) => withoutComments(css).replace(/@media[^{]*\{(?:[^{}]*\{[^{}]*\})*[^{}]*\}/g, "");
const rulesOf = (css: string) => [...always(css).matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({ selector: selector!.trim(), body: body! }));
const matches = (el: Element, selector: string) => { try { return el.matches(selector); } catch { return false; } };

/** The `background` the sheets give `el` (the last rule wins; every wallpaper rule outranks the base ones). `""` when none paints it. */
function fill(el: Element, wallpaper: boolean): string {
  let value = "";
  for (const sheet of wallpaper ? [...BASE, background] : BASE) {
    for (const { selector, body } of rulesOf(sheet)) {
      const painted = /(?:^|;)\s*background:\s*([^;]+)/.exec(body)?.[1];
      if (painted && selector.split(/,(?![^()]*\))/).some(s => matches(el, s.trim()))) value = painted.trim();
    }
  }
  return value === "transparent" ? "" : value;
}

async function shell() {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  renderWithApi(<App />, api);
  await screen.findByRole("contentinfo");
  return Object.fromEntries(BARS.map(bar => [bar, document.querySelector<HTMLElement>(bar)!])) as Record<string, HTMLElement>;
}

/** What the reader looks at: an element with text of its own, an icon, or a field. */
function marks(bar: Element): Element[] {
  return [bar, ...bar.querySelectorAll("*")].filter(el =>
    el.matches("svg, input") || [...el.childNodes].some(n => n.nodeType === Node.TEXT_NODE && n.textContent!.trim() !== ""));
}

/** Every element from `el` up to and including the bar that has a fill of its own, nearest first. */
function paints(el: Element, bar: Element, wallpaper: boolean): { el: Element; fill: string }[] {
  const found = [];
  for (let at: Element | null = el; at; at = at === bar ? null : at.parentElement) {
    const value = fill(at, wallpaper);
    if (value) found.push({ el: at, fill: value });
  }
  return found;
}

beforeEach(() => { document.documentElement.removeAttribute("data-bg"); });
afterEach(() => { document.documentElement.removeAttribute("data-bg"); });

// S-BG-4
it("without a background the title bar, sidebar and status bar are one opaque shell colour and nothing is a plate", async () => {
  const bars = await shell();
  for (const bar of BARS) expect(fill(bars[bar]!, false), bar).toBe("var(--sidebar)");
  for (const plate of document.querySelectorAll(".brand, .tb-right, .side-scroll, .side-bottom, .statusbar .slot")) expect(fill(plate, false), plate.className).toBe("");
});

// S-BG-4
it("with a background the three shell bars are cleared and the plate (the translucent panel colour) sits on what carries text", async () => {
  const bars = await shell();
  document.documentElement.dataset.bg = "on";
  for (const bar of BARS) expect(fill(bars[bar]!, true), bar).toBe("");
  const plates = [".titlebar > .brand", ".titlebar > .tb-right", ".statusbar > .slot[data-slot=left]", ".statusbar > .slot[data-slot=right]", ".sidebar > .side-scroll", ".sidebar > .side-bottom"];
  for (const selector of plates) {
    const plate = document.querySelector(selector);
    expect(plate, selector).not.toBeNull();
    expect(fill(plate!, true), selector).toBe(PLATE);
  }
});

// S-BG-4: AA is proved for text on a plate (S-BG-5), so no text may sit on the picture, and no plate on another plate.
it("every text, icon and field of the shell sits on exactly one plate or on an opaque field, never on the picture", async () => {
  const bars = await shell();
  document.documentElement.dataset.bg = "on";
  const bare: string[] = [];
  let checked = 0;
  for (const bar of BARS) {
    for (const el of marks(bars[bar]!)) {
      checked++;
      const found = paints(el, bars[bar]!, true);
      const plates = found.filter(p => p.fill === PLATE);
      if (found.length === 0) bare.push(`${bar}: ${el.outerHTML.slice(0, 80)} is on the picture`);
      else if (plates.length > 1) bare.push(`${bar}: ${el.outerHTML.slice(0, 80)} is on ${plates.length} plates`);
      else if (found[0]!.fill.startsWith("var(--bg-panel-") && found[0]!.fill !== PLATE) bare.push(`${bar}: a plate of another surface`);
    }
  }
  expect(checked).toBeGreaterThan(20);
  expect(bare).toEqual([]);
});

// S-BG-4
it("the gaps between the plates show the picture: the status bar's spacer and the sidebar and bars themselves carry no fill", async () => {
  const bars = await shell();
  document.documentElement.dataset.bg = "on";
  const spacer = bars[".statusbar"]!.querySelector(".sp")!;
  expect(paints(spacer, bars[".statusbar"]!, true)).toEqual([]);
  expect(paints(bars[".sidebar"]!, bars[".sidebar"]!, true)).toEqual([]);
  expect(paints(bars[".titlebar"]!, bars[".titlebar"]!, true)).toEqual([]);
});

// S-BG-4: the bars look as before when there is no picture, so every layout change is gated on it as well.
it("every wallpaper rule starts at html[data-bg=\"on\"], so a missing picture changes nothing", () => {
  const strange = rulesOf(background).map(r => r.selector).filter(s => !s.includes(".app-bg") && !s.startsWith('html[data-bg="on"]'));
  expect(strange).toEqual([]);
});

// S-BG-4: under high contrast or reduced transparency the layer is hidden, and the bars must not show the page colour in the gaps.
it("under high contrast or reduced transparency each bar is one plate again and the inner plates step aside", () => {
  const block = withoutComments(background).match(/@media \(forced-colors: active\), \(prefers-reduced-transparency: reduce\) \{([\s\S]*?)\n\}/)?.[1] ?? "";
  expect(block).toMatch(/html\[data-bg="on"\] :is\(\.titlebar, \.sidebar, \.statusbar\) \{ background: var\(--bg-panel-shell\); \}/);
  expect(block).toMatch(/\.titlebar > \.brand[^{}]*\) \{ background: transparent; \}/);
});
