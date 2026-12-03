import { expect, it } from "vitest";
import tokens from "../../styles/tokens.css?raw";
import { colour, contrast, luminance, over, themeTokens, type Rgba } from "../../test/colour";
import pictureCss from "./background.css?raw";

const plates = { canvas: "background", card: "card", shell: "sidebar" } as const;
const common = ["foreground", "muted-foreground", "meta-foreground", "destructive-text"];
// The surface-specific pairs match a11y.test.tsx: working text is canvas/card only.
const text = [...common, "agent-question-text", "status-warning-text", "agent-working", "status-success", "link"];
const marks = ["ring", "agent-question", "destructive", "agent-working", "status-success", "status-warning", "agent-sleeping", "selection-mark"];
const ratio = (fg: Rgba, bg: Rgba) => {
  const values = [luminance(over(fg, bg)), luminance(bg)].sort((a, b) => b - a);
  return (values[0]! + 0.05) / (values[1]! + 0.05);
};

// S-BG-5
it.each(["light", "dark"] as const)("%s default plates prove AA at both extreme pixels with Fade zero", theme => {
  const vars = themeTokens(theme);
  for (const [plate, base] of Object.entries(plates)) {
    for (const pixel of ["#000000", "#ffffff"]) {
      const alpha = vars[`bg-alpha-${plate}`];
      expect(alpha).toMatch(/^\d+%$/);
      const surface = over(colour(`color-mix(in srgb, var(--${base}) ${alpha}, transparent)`, vars), colour(pixel, vars));
      const foregrounds = [...(plate === "shell" ? common : text), `${base === "background" ? "card" : base}-foreground`];
      for (const [fgs, minimum] of [[foregrounds, 4.5], [marks, 3]] as const) {
        for (const fg of fgs) expect(ratio(colour(`var(--${fg})`, vars), surface), `${theme} ${plate} ${pixel} ${fg}`).toBeGreaterThanOrEqual(minimum);
      }
      // Hover is translucent in dark mode: composite over THIS plate, never the opaque card.
      const hover = over(colour("var(--hover-fill)", vars), surface);
      for (const fg of plate === "shell" ? common : [...common, "agent-question-text", "status-warning-text", "status-success", "link"]) {
        expect(ratio(colour(`var(--${fg})`, vars), hover)).toBeGreaterThanOrEqual(4.5);
      }
      for (const fg of marks) expect(ratio(colour(`var(--${fg})`, vars), hover)).toBeGreaterThanOrEqual(3);
      // Each colour channel of any wallpaper pixel stays between these composites. All text and
      // marks must stay on the opposite luminance side of the whole interval, not cross inside it.
      for (const fg of [...foregrounds, ...marks]) {
        const lightText = luminance(colour(`var(--${fg})`, vars)) > luminance(colour(`var(--${base})`, vars));
        expect(lightText ? luminance(colour(`var(--${fg})`, vars)) > luminance(surface) : luminance(colour(`var(--${fg})`, vars)) < luminance(surface)).toBe(true);
      }
    }
  }
  // Opaque selected rows, fields, tints and action fills retain their original PAIRS.
  for (const bg of ["sidebar-accent", "accent", "muted", "secondary", "popover"]) {
    for (const fg of common) expect(contrast(`--${fg}`, `--${bg}`, vars)).toBeGreaterThanOrEqual(4.5);
    for (const fg of marks) expect(contrast(`--${fg}`, `--${bg}`, vars)).toBeGreaterThanOrEqual(3);
  }
  for (const [fg, bg] of [["primary-foreground", "primary"], ["accent-foreground", "accent"], ["destructive-foreground", "destructive"]]) expect(contrast(`--${fg}`, `--${bg}`, vars)).toBeGreaterThanOrEqual(4.5);
  for (const [fg, bg] of [["secondary-foreground", "secondary"], ["sidebar-accent-foreground", "sidebar-accent"], ["popover-foreground", "popover"]]) expect(contrast(`--${fg}`, `--${bg}`, vars)).toBeGreaterThanOrEqual(4.5);
  expect(contrast("--destructive-text", "color-mix(in srgb, var(--destructive) 14%, var(--card))", vars)).toBeGreaterThanOrEqual(4.5);
});

/** The custom properties background.css sets on the root while a picture is on (`html[data-bg="on"] { … }`). */
const pictureVars = (): Record<string, string> => {
  const block = /html\[data-bg="on"\]\s*\{([^{}]*)\}/.exec(pictureCss.replace(/\/\*[\s\S]*?\*\//g, ""))?.[1] ?? "";
  return Object.fromEntries([...block.matchAll(/--([\w-]+):\s*([^;]+);/g)].map(m => [m[1]!, m[2]!.trim()]));
};

// S-BG-5, S-GL-9 (M20-T20): a tint that lies on a plate lies on the picture too. The sidebar's hover and multi-select fill (--sidebar-accent) is 6% white in dark and
// 5% black in light; over a white image (dark) or a black one (light) the text drawn on it fell under 4.5:1 (muted ink 3.76:1). With a picture on, the tint is opaque.
it.each(["light", "dark"] as const)("scrim_keeps_text_contrast_on_white_and_black_images (%s)", theme => {
  const vars = { ...themeTokens(theme), ...pictureVars() };
  const low: string[] = [];
  for (const [plate, base] of Object.entries(plates)) {
    for (const pixel of ["#000000", "#ffffff"]) {
      const surface = over(colour(`color-mix(in srgb, var(--${base}) ${vars[`bg-alpha-${plate}`]}, transparent)`, vars), colour(pixel, vars));
      const tint = over(colour("var(--sidebar-accent)", vars), surface);
      for (const [fgs, minimum] of [[[...common, "agent-question-text", "status-warning-text", "status-success", "link"], 4.5], [marks, 3]] as const) {
        for (const fg of fgs) {
          const found = ratio(colour(`var(--${fg})`, vars), tint);
          if (found < minimum) low.push(`${theme} ${plate} over ${pixel}: --${fg} on the tint is ${found.toFixed(2)}:1, needs ${minimum}:1`);
        }
      }
    }
  }
  expect(low).toEqual([]);
});

// S-BG-5, S-GL-9: pressing a row must preserve the same text and mark floors as hovering it.
it.each(["light", "dark"] as const)("pressed_wallpaper_tint_keeps_text_and_marks_readable (%s)", theme => {
  const vars = { ...themeTokens(theme), ...pictureVars() };
  const low: string[] = [];
  for (const [plate, base] of Object.entries(plates)) {
    for (const pixel of ["#000000", "#ffffff"]) {
      const surface = over(colour(`color-mix(in srgb, var(--${base}) ${vars[`bg-alpha-${plate}`]}, transparent)`, vars), colour(pixel, vars));
      const pressed = over(colour("var(--active-fill)", vars), surface);
      for (const [inks, minimum] of [[common, 4.5], [marks, 3]] as const) {
        for (const ink of inks) {
          const found = ratio(colour(`var(--${ink})`, vars), pressed);
          if (found < minimum) low.push(`${theme} ${plate} over ${pixel}: --${ink} is ${found.toFixed(2)}:1, needs ${minimum}:1`);
        }
      }
    }
  }
  expect(low).toEqual([]);
});

// S-BG-5
it("declares plain theme alphas and exactly one shared root plate formula per surface", () => {
  const css = tokens.replace(/\/\*[\s\S]*?\*\//g, "");
  const blocks = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
  const root = blocks.find(([, selector]) => selector?.trim() === ":root")?.[2] ?? "";
  expect(root).toContain("--bg-panel-less: 0%;");
  expect(root).toContain("--bg-blur-radius: 8px;");
  expect([...css.matchAll(/--bg-panel-less\s*:/g)]).toHaveLength(1);
  for (const [plate, base] of Object.entries(plates)) {
    expect(root).toContain(`--bg-panel-${plate}: color-mix(in srgb, var(--${base}) calc(var(--bg-alpha-${plate}) - var(--bg-panel-less)), transparent);`);
    expect([...css.matchAll(new RegExp(`--bg-panel-${plate}\\s*:`, "g"))]).toHaveLength(1);
    for (const theme of ["light", "dark"] as const) {
      const block = blocks.find(([, selector]) => selector?.includes(`[data-theme="${theme}"]`))?.[2] ?? "";
      expect(block).toMatch(new RegExp(`--bg-alpha-${plate}:\\s*\\d+%;`));
      expect(themeTokens(theme)[`bg-alpha-${plate}`]).toMatch(/^\d+%$/);
    }
  }
});

// S-BG-4 (user, 21/11/2026): the picture must look the same across the whole window, so every surface uses one veil strength per theme.
it.each(["light", "dark"] as const)("%s uses one veil strength for canvas, shell and card", theme => {
  const vars = themeTokens(theme);
  expect(vars["bg-alpha-shell"]).toBe(vars["bg-alpha-canvas"]);
  expect(vars["bg-alpha-card"]).toBe(vars["bg-alpha-canvas"]);
});
