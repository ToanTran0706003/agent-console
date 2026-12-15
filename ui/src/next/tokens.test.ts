import { expect, it } from "vitest";
import css from "./tokens.css?raw";

const values = new Map([...css.matchAll(/--([\w-]+):\s*([^;]+);/g)].map(m => [m[1]!, m[2]!]));
const rgb = (role: string) => values.get(role)!.match(/[a-f\d]{2}/gi)!.map(hex => parseInt(hex, 16));
function contrast(role: string, surface: string, opacity = 0) {
  const ink = rgb("ink");
  const luminance = (channels: number[]) => channels.reduce((sum, c, i) => {
    const s = c / 255;
    return sum + [0.2126, 0.7152, 0.0722][i]! * (s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4);
  }, 0);
  const a = luminance(rgb(role));
  const b = luminance(rgb(surface).map((c, i) => c * (1 - opacity) + ink[i]! * opacity));
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

it("scopes the final palette, motion, local fonts and focus to the new root", () => {
  expect(css.trimStart()).toMatch(/^\[data-ui="next"\]\s*\{/);
  expect(css).not.toMatch(/url\(|@import/i);
  expect(values.size).toBe([...css.matchAll(/--[\w-]+:/g)].length);
  expect(Object.fromEntries(values)).toMatchObject({
    frame: "#0c0e11", pane: "var(--frame)", panel: "#13161a", bar: "#191c21", pop: "#1b1e24",
    ink: "#dce0e5", soft: "#b2b8c2", mute: "#8b929d", rule: "#252930", raised: "#2c313a",
    attention: "#dec184", running: "#8fae7c", added: "#a1c181", removed: "#dc868b",
    claude: "#d97757", codex: "#e6e8ec", "surface-hover": "color-mix(in srgb, var(--ink) 5%, transparent)",
    field: "var(--surface-hover)", selection: "color-mix(in srgb, var(--ink) 9%, transparent)",
    "body-size": "13px", "secondary-size": "12px", "footer-size": "12px",
    "body-line": "20px", "secondary-line": "16px", "heading-size": "16px", "heading-line": "24px",
    code: "var(--regular) var(--body-size)/var(--body-line) var(--code-family)",
    "drop-curve": "cubic-bezier(.22,1,.36,1)", "seam-duration": "160ms", "seam-delay": "120ms",
    duration: "140ms", "radius-control": "4px", "radius-container": "8px",
  });
  expect(css).toContain("outline: 2px solid var(--ink)");
  expect(css).toContain("outline-offset: 1px");
  expect(css).toMatch(/prefers-reduced-motion: reduce[\s\S]*animation: none[\s\S]*transition: none[\s\S]*scroll-behavior: auto/);
});

it("checks text and essential graphics against actual opaque and composited surfaces", () => {
  for (const surface of ["frame", "panel", "bar", "pop", "raised"]) {
    for (const opacity of [0, .05, .09]) {
      for (const role of ["ink", "soft"]) expect(contrast(role, surface, opacity)).toBeGreaterThanOrEqual(4.5);
      for (const role of ["attention", "running", "added", "removed", "claude", "codex"])
        expect(contrast(role, surface, opacity)).toBeGreaterThanOrEqual(3);
    }
    if (surface !== "raised") expect(contrast("mute", surface)).toBeGreaterThanOrEqual(4.5);
  }
  expect(contrast("mute", "raised")).toBeLessThan(4.5);
  expect(contrast("rule", "frame")).toBeLessThan(3);
  expect(contrast("frame", "ink")).toBeGreaterThanOrEqual(4.5);
});

it("uses a single thin scrollbar theme across next UI scroll areas and portals", () => {
  const theme = css.match(/\[data-ui="next"\] \*\s*\{([^}]+)\}/)?.[1] ?? "";
  expect(theme).toContain("scrollbar-width: thin");
  expect(theme).toContain("scrollbar-color: var(--mute) transparent");
  expect(css).toMatch(/\[data-ui="next"\] ::-webkit-scrollbar-button\s*\{\s*display: none;/);
  expect(css).toMatch(/::-webkit-scrollbar-thumb\s*\{\s*background: var\(--mute\)/);
  const styles = import.meta.glob<string>("./**/*.css", { query: "?raw", import: "default", eager: true });
  for (const [path, source] of Object.entries(styles)) {
    if (path !== "./tokens.css") expect(source, path).not.toMatch(/scrollbar-color:|scrollbar-width:\s*thin|::-webkit-scrollbar/);
  }
});
