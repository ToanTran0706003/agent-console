import { render } from "@testing-library/react";
import { createElement } from "react";
import { expect, it } from "vitest";

const files = import.meta.glob("./background.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const css = () => files["./background.css"] ?? "";
const rules = () => [...css().replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)];

// S-BG-4
it("isolates one fixed decorative layer without permanent compositor promotion", () => {
  expect(css().split("\n")[0]).toBe("/* @scale-checked */");
  const layer = rules().find(([, selector]) => selector?.trim() === ".app-bg")?.[2] ?? "";
  for (const declaration of ["position: fixed", "inset: 0", "z-index: -1", "pointer-events: none", "contain: strict", "opacity: 0"]) expect(layer).toContain(declaration);
  expect(layer).toContain("transition: opacity var(--dur-slow)");
  expect(css()).not.toMatch(/backdrop-filter|background-attachment|(?:^|[;{\s])animation\s*:/);
  const promoted = rules().filter(([, , body]) => body?.includes("will-change"));
  expect(promoted).toHaveLength(1);
  expect(promoted[0]?.[1]).toContain('html[data-bg="on"][data-bg-animated="on"]');
  expect(css()).toMatch(/data-bg-blur="on"[^{}]*\{[^}]*filter: blur\(var\(--bg-blur-radius\)\)/);
  expect(css()).toMatch(/data-bg-blur="on"[^{}]*\{[^}]*inset: calc\(-1 \* var\(--bg-blur-radius\)\)/);
  expect(css()).toContain("var(--bg-image");
  for (const variable of ["size", "position", "repeat", "dim"]) expect(css()).toContain(`var(--bg-${variable}`);
});

// S-BG-4
it("dims with the theme window colour and never changes the terminal or its WebGL canvas", () => {
  const scrim = rules().find(([, selector]) => selector?.trim() === ".app-bg::after")?.[2] ?? "";
  expect(scrim).toContain("background: color-mix(in srgb, var(--background) var(--bg-dim, 40%), transparent)");
  expect(scrim).toContain("position: absolute");
  expect(scrim).toContain("inset: 0");
  for (const [, selector] of rules()) expect(selector).not.toMatch(/\.term\b|canvas/);
});

// S-BG-5
it("hides the picture for forced colours and reduced transparency, and removes motion", () => {
  for (const media of ["forced-colors: active", "prefers-reduced-transparency: reduce"]) {
    expect(css()).toContain(`(${media})`);
    expect(css()).toMatch(new RegExp(`${media}\\)[^{]*\\{\\s*\\.app-bg\\s*\\{[^}]*display: none`));
  }
  expect(css()).toMatch(/prefers-reduced-motion: reduce\)\s*\{\s*\.app-bg\s*\{[^}]*transition: none/);
});

// S-BG-4
it("wallpaper OFF applies no surface override, ON activates every plate rule", () => {
  const surfaceRules = rules().filter(([, , body]) => /background:\s*(?:var\(--bg-panel-|transparent)/.test(body ?? ""));
  expect(surfaceRules).toHaveLength(4);
  const host = document.createElement("div");
  host.innerHTML = '<div class="app"><main class="main"></main><aside class="sidebar"></aside><aside class="details"></aside></div>';
  document.body.append(host);
  try {
    document.documentElement.removeAttribute("data-bg");
    for (const [, selector] of surfaceRules) {
      expect(selector?.trim().startsWith('html[data-bg="on"] :is(')).toBe(true);
      expect(host.querySelector(selector!.trim())).toBeNull();
    }
    document.documentElement.dataset.bg = "on";
    for (const [, selector] of surfaceRules) expect(host.querySelector(selector!.trim())).not.toBeNull();
  } finally { host.remove(); document.documentElement.removeAttribute("data-bg"); }
});

// S-BG-4
it("renders only an aria-hidden noninteractive div and mounts it first in the app", async () => {
  const { BackgroundLayer } = await import("./BackgroundLayer");
  const { container } = render(createElement(BackgroundLayer));
  expect(container.innerHTML).toBe('<div class="app-bg" aria-hidden="true"></div>');
  const app = await import("../../app/App.tsx?raw");
  expect(app.default).toMatch(/<div className=\{`app[^\n]*\n\s*<BackgroundLayer \/>/);
});
