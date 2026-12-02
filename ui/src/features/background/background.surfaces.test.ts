import { expect, it } from "vitest";
import { surfaces } from "./surfaces";
import css from "./background.css?raw";

const sheets = import.meta.glob("../../**/*.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;

// S-BG-4, S-VI-19: wallpaper does not flatten the raised selected tab or the sheet's rounded corner.
it("wallpaper_preserves_raised_tabs_and_the_sheet_corner", () => {
  for (const selector of [".session-tab.selected", ".session-tab.selected .session-tab-close"]) {
    expect(surfaces.opaque).toContain(selector);
    expect(surfaces.canvas).not.toContain(selector);
  }
  expect(css).not.toMatch(/border(?:-top-left)?-radius:\s*0/);
  expect(surfaces.canvas).toContain(".details");
  expect(surfaces.card).not.toContain(".details");
});
function unclassified(css: string) {
  return [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .filter(([, , body]) => /(?:^|;)\s*background(?:-color)?\s*:\s*var\(--(?:background|sidebar|card)\)\s*(?:!important\s*)?(?:;|$)/.test(body!))
    .flatMap(([, selectors]) => selectors!.split(/,(?![^()]*\))/).map(s => s.trim()))
    .filter(selector => Object.values(surfaces).filter(list => (list as readonly string[]).includes(selector)).length !== 1);
}

// S-BG-4
it("classifies every canvas, shell and card CSS selector exactly once", () => {
  expect(Object.keys(surfaces)).toEqual(["shell", "canvas", "card", "cleared", "opaque"]);
  expect(Object.entries(sheets).flatMap(([file, css]) => unclassified(css).map(s => `${file}: ${s}`))).toEqual([]);
  const all = Object.values(surfaces).flat();
  expect(new Set(all).size).toBe(all.length);
});

// S-BG-4
it("rejects a newly introduced surface, including grouped and background-color rules", () => {
  expect(unclassified(".future, .future:hover { background-color: var(--card); }" )).toEqual([".future", ".future:hover"]);
  expect(unclassified("@media (min-width: 1px) { .future { background: var(--sidebar) } }" )).toEqual([".future"]);
  expect(unclassified("/* .future { background: var(--card); } */")).toEqual([]);
});

// S-BG-4
it("overrides precisely the plates and cleared surfaces, leaving terminal and opaque content alone", () => {
  for (const category of ["shell", "canvas", "card", "cleared"] as const) {
    const fill = category === "cleared" ? "transparent" : `var(--bg-panel-${category})`;
    const rule = [...css.matchAll(/html\[data-bg="on"\] :is\(([^{}]+)\)\s*\{\s*background:\s*([^;]+);\s*\}/g)].find(m => m[2] === fill);
    if (surfaces[category].length === 0) expect(rule).toBeUndefined();
    else expect(rule?.[1]?.split(",").map(s => s.trim())).toEqual(surfaces[category]);
  }
  expect(surfaces.opaque).toContain(".term");
  const overridden = [...css.matchAll(/html\[data-bg="on"\] :is\(([^{}]+)\)/g)].flatMap(m => m[1]!.split(",").map(s => s.trim()));
  for (const selector of surfaces.opaque) expect(overridden).not.toContain(selector);
});
