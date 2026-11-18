import { describe, expect, test } from "vitest";
import tokens from "./tokens.css?raw";
import base from "./base.css?raw";
import html from "../../index.html?raw";

function declarations(css: string) {
  return Object.fromEntries([...css.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(m => [m[1]!, m[2]!.trim()]));
}

const blocks = [...tokens.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
const shared = Object.assign({}, ...blocks.filter(m => m[1]!.includes(":root") || m[1]!.includes('data-theme="light"')).map(m => declarations(m[2]!)));
const themes = {
  light: shared as Record<string, string>,
  dark: Object.assign({}, ...blocks.filter(m => m[1]!.includes(":root") || m[1]!.includes('data-theme="dark"')).map(m => declarations(m[2]!))) as Record<string, string>,
};

describe("P1 design-system palette and compatibility", () => {
  test("both themes expose the colour and scale values agreed in the design system", () => {
    const specified = {
      light: { "--background": "#ffffff", "--foreground": "#0a0a0a", "--sidebar": "#f5f5f5", "--primary": "#171717", "--primary-foreground": "#fafafa", "--muted-foreground": "#696969", "--ring": "#808080" },
      dark: { "--background": "#0a0a0a", "--foreground": "#f0f0f0", "--sidebar": "#2a2a2a", "--primary": "#e5e5e5", "--primary-foreground": "#171717", "--muted-foreground": "#acacac", "--ring": "#949494" },
    };
    for (const [theme, actual] of Object.entries(themes)) {
      for (const [name, value] of Object.entries({ ...specified[theme as keyof typeof specified], "--radius-md": "8px", "--chat-max": "46rem", "--h-md": "36px", "--z-tooltip": "90", "--dur-base": "150ms" })) {
        expect(actual[name], `${theme} ${name}`).toBe(value);
      }
    }
  });

  // P9b: the P1 compatibility aliases are gone; nothing may define or read them again (C10 tokens only)
  test("no legacy alias tokens are defined or used", () => {
    const legacy = ["canvas", "surface", "shell", "bg2", "bg3", "hover", "line", "line-strong", "text", "sub", "faint", "ok", "ok-soft", "warn", "warn-soft", "bad", "bad-soft", "org", "org-soft", "term", "termtext", "shadow", "r", "mono", "blue", "blue-soft", "acc", "acc-hover", "on-acc", "bub", "branch", "badge"];
    for (const palette of Object.values(themes)) for (const name of legacy) expect(palette[`--${name}`], name).toBeUndefined();
    const sources = import.meta.glob<string>(["../**/*.css", "../**/*.tsx", "!../**/*.test.tsx"], { query: "?raw", import: "default", eager: true });
    const used = new RegExp(`var\\(--(${legacy.join("|")})\\)`);
    for (const [file, text] of Object.entries(sources)) expect(used.test(text), file).toBe(false);
  });

  test("body, placeholders, selection and global focus use accessible semantic colours", () => {
    expect(base).toMatch(/font:\s*14px\/20px var\(--font-sans\)/);
    expect(base).toMatch(/letter-spacing:\s*0\.01em/);
    expect(base).toMatch(/::placeholder\s*\{[^}]*color:\s*var\(--muted-foreground\)/);
    expect(base).toMatch(/outline:\s*2px solid var\(--ring\)/);
    expect(base).toContain("var(--link) 25%");
    expect(html).toContain('name="color-scheme" content="light dark"');
    expect(html).toContain('rel="icon"');
  });

  test("text, placeholders, state, control edges and focus pairs meet WCAG in both themes", () => {
    // the full table, with selected, hovered and tinted rows and see-through surfaces, is in a11y.test.tsx (S-GL-9)
    type RGB = [number, number, number];
    const colour = (name: string, palette: Record<string, string>): RGB => {
      const value = palette[`--${name}`];
      if (!value) throw new Error(`Missing --${name}`);
      if (value.startsWith("var(")) return colour(value.slice(6, -1), palette);
      const mix = value.match(/^color-mix\(in srgb, var\(--([\w-]+)\) (\d+)%, var\(--([\w-]+)\)\)$/);
      if (mix) {
        const a = colour(mix[1]!, palette), b = colour(mix[3]!, palette), weight = Number(mix[2]) / 100;
        return a.map((c, i) => c * weight + b[i]! * (1 - weight)) as RGB;
      }
      if (!/^#[\da-f]{6}$/i.test(value)) throw new Error(`Unsupported colour ${value}`);
      return [1, 3, 5].map(i => parseInt(value.slice(i, i + 2), 16)) as RGB;
    };
    const luminance = (rgb: RGB) => rgb.map(c => c / 255).map(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4).reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i]!, 0);
    const pairs: [string, string[], number][] = [
      ["foreground", ["background", "card", "sidebar"], 4.5],
      ["muted-foreground", ["background", "card", "muted", "sidebar", "sidebar-accent"], 4.5],
      ["primary-foreground", ["primary"], 4.5], ["destructive", ["card"], 4.5],
      ["sidebar-accent-foreground", ["sidebar-accent"], 4.5],
      ["destructive-foreground", ["destructive"], 4.5], ["status-success", ["card", "sidebar"], 4.5],
      ["status-warning-text", ["card"], 4.5], ["agent-working", ["card", "sidebar"], 4.5],
      ["agent-question", ["card", "sidebar"], 3], ["agent-question-text", ["card"], 4.5],
      ["link", ["card"], 4.5], ["unread", ["card"], 3],
      ["ring", ["background", "card", "sidebar"], 3], ["control-border", ["background", "card", "sidebar"], 3],
    ];
    for (const [theme, palette] of Object.entries(themes)) for (const [fg, backgrounds, threshold] of pairs) for (const bg of backgrounds) {
      const a = luminance(colour(fg, palette)), b = luminance(colour(bg, palette));
      expect((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05), `${theme}: ${fg} on ${bg}`).toBeGreaterThanOrEqual(threshold);
    }
  });
});
