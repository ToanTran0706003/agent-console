import { describe, expect, it } from "vitest";
import tokens from "../../styles/tokens.css?raw";
import { PROJECT_COLORS, PROJECT_SWATCHES, projectDisplayColor } from "./colors";

type Rgb = number[];
const blocks = [...tokens.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
const theme = (mode: "light" | "dark") => Object.assign({}, ...blocks.filter(b => b[1]!.includes(":root") || b[1]!.includes(`data-theme="${mode}"`))
  .map(b => Object.fromEntries([...b[2]!.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(d => [d[1]!, d[2]!.trim()])))) as Record<string, string>;
const isHex = (value: string | undefined): value is string => /^#[0-9a-f]{6}$/i.test(value ?? "");
const rgb = (hex: string): Rgb => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
const linear = (v: number) => { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
const luminance = (c: Rgb) => 0.2126 * linear(c[0]!) + 0.7152 * linear(c[1]!) + 0.0722 * linear(c[2]!);
const ratio = (a: Rgb, b: Rgb) => (Math.max(luminance(a), luminance(b)) + 0.05) / (Math.min(luminance(a), luminance(b)) + 0.05);
const hsl = (c: Rgb) => {
  const [r, g, b] = c.map(v => v / 255) as [number, number, number];
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
  let hue = 0;
  if (d) { hue = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4; hue = (hue * 60 + 360) % 360; }
  const l = (max + min) / 2;
  return { hue, saturation: d ? (d / (1 - Math.abs(2 * l - 1))) * 100 : 0 };
};
const hueGap = (a: number, b: number) => { const d = Math.abs(a - b) % 360; return Math.min(d, 360 - d); };
const oklab = (c: Rgb) => {
  const [r, g, b] = c.map(linear) as [number, number, number];
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
};
const distance = (a: Rgb, b: Rgb) => { const x = oklab(a), y = oklab(b); return Math.hypot(x[0]! - y[0]!, x[1]! - y[1]!, x[2]! - y[2]!); };

/** The state and accent colours a project colour must not be taken for: red, orange (needs you), amber, green, cyan. */
const STATE_TOKENS = ["--primary", "--ring", "--link", "--selection-mark", "--destructive", "--status-success", "--status-warning", "--agent-working", "--agent-question", "--agent-question-text", "--need-fill"];
const LEGACY = ["#b45309", "#2563eb", "#4d7c5f", "#7c3aed", "#be185d", "#475569"];

// S-VI-1, S-GL-9 (M20-T18): six muted colours; none can be read as a state, all stay readable in both themes.
describe("project_palette_has_no_state_hue", () => {
  it("is six distinct lower-case hex colours, and the legacy list is untouched", () => {
    expect(PROJECT_SWATCHES).toHaveLength(6);
    expect(new Set(PROJECT_SWATCHES).size).toBe(6);
    for (const swatch of PROJECT_SWATCHES) expect(swatch).toMatch(/^#[0-9a-f]{6}$/);
    // PROJECT_COLORS mirrors the core's list and is still the database-connection palette: it must not move.
    expect([...PROJECT_COLORS]).toEqual(LEGACY);
    for (const swatch of PROJECT_SWATCHES) expect(LEGACY).not.toContain(swatch);
  });

  it("keeps every swatch at least 30° of hue from every state colour in both themes, and muted", () => {
    expect(PROJECT_SWATCHES).toHaveLength(6);
    const states = (["light", "dark"] as const).flatMap(mode => STATE_TOKENS.map(token => ({ token: `${mode} ${token}`, value: theme(mode)[token] })).filter(s => isHex(s.value)));
    expect(states.length).toBeGreaterThanOrEqual(16);
    for (const swatch of PROJECT_SWATCHES) {
      const { hue, saturation } = hsl(rgb(swatch));
      for (const state of states) expect(hueGap(hue, hsl(rgb(state.value!)).hue), `${swatch} against ${state.token}`).toBeGreaterThanOrEqual(30);
      expect(saturation, `${swatch} saturation`).toBeLessThanOrEqual(46);
    }
  });

  it("is readable: the tinted letter is AA on the tile and the swatch is a visible shape in both themes", () => {
    expect(PROJECT_SWATCHES).toHaveLength(6);
    for (const mode of ["light", "dark"] as const) {
      const palette = theme(mode);
      const foreground = rgb(palette["--foreground"]!), tile = rgb(palette["--hover-fill"]!);
      for (const swatch of PROJECT_SWATCHES) {
        // The letter is 60% of the swatch in 40% of --foreground (sidebar.css `.sidebar .mono.has-project-color`).
        const letter = rgb(swatch).map((v, i) => v * 0.6 + foreground[i]! * 0.4);
        expect(ratio(letter, tile), `${mode} ${swatch} letter`).toBeGreaterThanOrEqual(4.5);
        for (const surface of ["--popover", "--card", "--background", "--sidebar"]) {
          expect(ratio(rgb(swatch), rgb(palette[surface]!)), `${mode} ${swatch} on ${surface}`).toBeGreaterThanOrEqual(3);
        }
      }
    }
  });

  it("keeps the swatches apart from one another", () => {
    expect(PROJECT_SWATCHES).toHaveLength(6);
    for (const [i, a] of PROJECT_SWATCHES.entries()) for (const b of PROJECT_SWATCHES.slice(i + 1)) expect(distance(rgb(a), rgb(b)), `${a} and ${b}`).toBeGreaterThanOrEqual(0.1);
  });
});

// S-VI-12 (M20-T18): a stored colour is drawn through one helper; nothing is rewritten.
describe("old_project_colour_maps_to_new", () => {
  it("maps each legacy colour to its frozen nearest swatch", () => {
    const table = Object.fromEntries(LEGACY.map(color => [color, projectDisplayColor(color)]));
    expect(table).toEqual({
      "#b45309": "#9c4f80", "#2563eb": "#6f56b3", "#4d7c5f": "#676a79",
      "#7c3aed": "#6f56b3", "#be185d": "#9c4f80", "#475569": "#676a79",
    });
    for (const display of Object.values(table)) expect(PROJECT_SWATCHES).toContain(display);
  });

  it("gives no colour for none, nothing valid, or an empty string; and a swatch gives itself", () => {
    expect(projectDisplayColor("")).toBe("");
    for (const bad of [" ", "#", "#12", "#1234", "blue", "##abc", "#ggg", "1234567"]) expect(projectDisplayColor(bad), JSON.stringify(bad)).toBe("");
    for (const swatch of PROJECT_SWATCHES) expect(projectDisplayColor(swatch)).toBe(swatch);
  });

  it("reads case and short forms the way the core stores them, and picks the nearest swatch for any other colour", () => {
    expect(projectDisplayColor("#B45309")).toBe("#9c4f80");
    expect(projectDisplayColor("B45309")).toBe("#9c4f80");
    expect(projectDisplayColor("#9C4F80")).toBe("#9c4f80");
    // #abc is #aabbcc, a light blue-grey: some swatch, never the empty string.
    expect(PROJECT_SWATCHES).toContain(projectDisplayColor("#abc"));
    // A shade next to a swatch is that swatch.
    expect(projectDisplayColor("#7f87b5")).toBe("#7e86b4");
    expect(projectDisplayColor("#9b5081")).toBe("#9c4f80");
    // Pure black and white are the nearest neutral, not a hue.
    for (const plain of ["#000000", "#ffffff"]) expect(PROJECT_SWATCHES).toContain(projectDisplayColor(plain));
  });

  it("is a pure function: the same input, the same swatch, and a drawn colour draws as itself", () => {
    for (const color of [...LEGACY, ...PROJECT_SWATCHES, "#123456", "#fedcba"]) {
      const once = projectDisplayColor(color);
      expect(projectDisplayColor(color)).toBe(once);
      expect(projectDisplayColor(once)).toBe(once);
    }
  });
});
