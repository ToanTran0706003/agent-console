import { expect, it } from "vitest";
import { colour, themeTokens } from "../../test/colour";
import css from "./background.css?raw";

const rules = [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)];
function pictureFill(pane: Element) {
  let fill = "transparent";
  for (const [, selector, body] of rules) {
    const background = /(?:^|;)\s*background:\s*([^;]+)/.exec(body!)?.[1];
    if (background && pane.matches(selector!.trim())) fill = background.trim();
  }
  return fill;
}

// S-BG-5, S-VI-9: an overlay covers chat, while a docked pane still reveals the wallpaper.
it.each(["light", "dark"] as const)("%s wallpaper makes floating Details opaque without changing its docked plate", theme => {
  const host = document.createElement("div");
  host.className = "app details-open details-overlay";
  host.innerHTML = '<aside class="details"></aside>';
  document.body.append(host);
  document.documentElement.dataset.bg = "on";
  const pane = host.firstElementChild!;
  const vars = themeTokens(theme);
  // The browser probe also covers real calc()/cascade resolution at each viewport.
  vars["bg-panel-canvas"] = "color-mix(in srgb, var(--background) " + vars["bg-alpha-canvas"] + ", transparent)";
  try {
    expect(colour(pictureFill(pane), vars)[3]).toBe(1);
    host.classList.remove("details-overlay");
    expect(colour(pictureFill(pane), vars)[3]).toBe(Number.parseFloat(vars["bg-alpha-canvas"]!) / 100);
    document.documentElement.removeAttribute("data-bg");
    expect(pictureFill(pane)).toBe("transparent");
  } finally {
    host.remove();
    document.documentElement.removeAttribute("data-bg");
  }
});

