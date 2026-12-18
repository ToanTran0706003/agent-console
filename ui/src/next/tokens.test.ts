import { expect, it } from "vitest";
import { colour, luminance, over, type Rgba } from "../test/colour";
import css from "./tokens.css?raw";

const root = css.split('[data-ui="next"]')[1]!.split("}")[0]!;
const values = new Map([...root.matchAll(/--([\w-]+):\s*([^;]+);/g)].map(m => [m[1]!, m[2]!]));
const palette = Object.fromEntries([...values].map(([role, value]) => [
  role, value.replace(/^rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)$/, "rgb($1 $2 $3 / $4)"),
]));
const read = (role: string) => colour(`var(--${role})`, palette);
function contrast(foreground: Rgba, background: Rgba) {
  const a = luminance(over(foreground, background));
  const b = luminance(background);
  return (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
}
it("keeps look v2 text and status colours at WCAG contrast on every required surface", () => {
  expect(values.has("faint"), "--faint must be defined").toBe(true);
  for (const surface of ["frame", "pane", "pop"]) {
    const background = read(surface);
    const selected = over(read("selection"), background);
    for (const role of ["ink", "soft", "mute", "faint"]) {
      expect(contrast(read(role), background), `${role} on ${surface}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(read(role), selected), `${role} on selected ${surface}`).toBeGreaterThanOrEqual(4.5);
    }
    if (surface !== "pop") {
      for (const role of ["running", "attention", "done", "error"]) {
        expect(contrast(read(role), background), `${role} on ${surface}`).toBeGreaterThanOrEqual(3);
      }
    }
  }
});

it("scopes the final palette, motion, local fonts and focus to the new root", () => {
  expect(css.trimStart()).toMatch(/^@import "\.\.\/styles\/fonts\.css";\s*\[data-ui="next"\]\s*\{/);
  expect(css.replace('@import "../styles/fonts.css";', "")).not.toMatch(/url\(|@import/i);
  expect(values.size).toBe([...root.matchAll(/--[\w-]+:/g)].length);
  expect(Object.fromEntries(values)).toMatchObject({
    frame: "#0e0e14", base: "#0a0a0f", pane: "#14141c", panel: "var(--frame)", bar: "var(--frame)", pop: "#17171f",
    ink: "#ecebf2", soft: "#b3b1c0", mute: "#a09db0", faint: "#918ea2", rule: "rgba(255,255,255,.07)",
    "rule-strong": "rgba(255,255,255,.11)", raised: "#16161e",
    attention: "#e8b45a", running: "#7ba8ff", done: "#5fd39a", error: "#f07a7a",
    added: "#81b88b", removed: "#e07a6a", modified: "#e2c08d",
    claude: "#e07a4f", codex: "#b4a4f5", "surface-hover": "color-mix(in srgb, var(--ink) 5%, transparent)",
    field: "var(--surface-hover)", selection: "rgba(255,255,255,.07)", "selection-ring": "rgba(255,255,255,.11)",
    sans: 'var(--user-font-sans, "Geist", "Segoe UI Variable Text", "Segoe UI", sans-serif)',
    "code-family": '"JetBrains Mono", "Cascadia Mono", Consolas, monospace',
    "body-size": "13px", "secondary-size": "12px", "footer-size": "12px",
    "body-line": "20px", "secondary-line": "16px", "heading-size": "16px", "heading-line": "24px",
    code: "var(--regular) var(--body-size)/var(--body-line) var(--code-family)",
    ease: "cubic-bezier(.22,1,.36,1)", "drop-curve": "var(--ease)",
    "seam-duration": "var(--duration-long)", "seam-delay": "120ms",
    duration: "150ms", "duration-long": "200ms", "radius-control": "8px",
    "radius-card": "11px", "radius-pane": "13px", "radius-window": "16px", "radius-container": "var(--radius-card)",
  });
  expect(css).toContain("outline: 2px solid var(--ink)");
  expect(css).toContain("outline-offset: 1px");
  expect(css).toMatch(/prefers-reduced-motion: reduce[\s\S]*--duration: 0ms;[\s\S]*--duration-long: 0ms;/);
  expect(css).toMatch(/prefers-reduced-motion: reduce[\s\S]*animation: none[\s\S]*transition: none[\s\S]*scroll-behavior: auto/);
});

it("checks text and essential graphics against actual opaque and composited surfaces", () => {
  for (const surface of ["base", "frame", "panel", "bar", "pane", "pop", "raised"]) {
    const background = read(surface);
    for (const fill of [background, over(read("surface-hover"), background), over(read("selection"), background)]) {
      for (const role of ["ink", "soft", "mute", "faint"]) expect(contrast(read(role), fill), role).toBeGreaterThanOrEqual(4.5);
      for (const role of ["attention", "running", "done", "error", "added", "removed", "modified", "claude", "codex"])
        expect(contrast(read(role), fill), role).toBeGreaterThanOrEqual(3);
    }
  }
  expect(contrast(read("rule"), read("frame"))).toBeLessThan(3);
  expect(contrast(read("frame"), read("ink"))).toBeGreaterThanOrEqual(4.5);
});

it("preserves light theme pane, background and selection aliases", () => {
  const light = css.split('html[data-theme="light"] [data-ui="next"]')[1]?.split("}")[0];
  expect(light).toContain("--base: var(--frame);");
  expect(light).toContain("--pane: var(--frame);");
  expect(light).toContain("--selection: color-mix(in srgb, var(--ink) 9%, transparent);");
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
