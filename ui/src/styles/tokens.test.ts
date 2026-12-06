import { describe, expect, test } from "vitest";
import tokens from "./tokens.css?raw";
import base from "./base.css?raw";
import fonts from "./fonts.css?raw";
import html from "../../index.html?raw";
import { contrast, themeTokens } from "../test/colour";
import { terminalTheme } from "../features/terminal/theme";
import { SETTINGS_BLOCK_DEFAULTS } from "../ipc/seed";

function declarations(css: string) {
  return Object.fromEntries([...css.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(m => [m[1]!, m[2]!.trim()]));
}

const blocks = [...tokens.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
const shared = Object.assign({}, ...blocks.filter(m => m[1]!.includes(":root") || m[1]!.includes('data-theme="light"')).map(m => declarations(m[2]!)));
const themes = {
  light: shared as Record<string, string>,
  dark: Object.assign({}, ...blocks.filter(m => m[1]!.includes(":root") || m[1]!.includes('data-theme="dark"')).map(m => declarations(m[2]!))) as Record<string, string>,
};

// S-VI-3, S-VI-19: Appendix G with the T29 measured contrast exception for meta ink; terminal tokens belong to T32.
const macTokens: Record<string, [string, string]> = {
  background: ["#1d1e21", "#ffffff"], chrome: ["#2a2b2f", "#e8e8eb"], sidebar: ["#2a2b2f", "#e8e8eb"],
  card: ["#242528", "#f7f7f8"], popover: ["#2a2b2f", "#ffffff"], "dialog-surface": ["#2a2b2f", "#ffffff"],
  "code-surface": ["#26272b", "#f5f5f7"], foreground: ["#dcdcdf", "#242427"],
  "card-foreground": ["#dcdcdf", "#242427"], "popover-foreground": ["#dcdcdf", "#242427"], "sidebar-foreground": ["#dcdcdf", "#242427"],
  "muted-foreground": ["#a1a3a9", "#55575e"], "meta-foreground": ["#a1a3ac", "#5f6168"],
  border: ["#303236", "#e4e4e7"], "sidebar-border": ["#303236", "#e4e4e7"], "menu-border": ["#303236", "#e4e4e7"],
  "dialog-border": ["#303236", "#e4e4e7"], "split-divider": ["#303236", "#e4e4e7"],
  "panel-line": ["#36383d", "#d6d6db"], input: ["#3d3f45", "#cfd0d6"],
  fill: ["#36383d", "#dcdce1"], secondary: ["#36383d", "#dcdce1"], muted: ["#36383d", "#dcdce1"], accent: ["#36383d", "#dcdce1"], "hover-fill": ["#36383d", "#dcdce1"],
  "sidebar-accent": ["rgb(255 255 255 / 0.06)", "rgb(0 0 0 / 0.05)"], field: ["#35373c", "#dcdce0"], "field-raised": ["#26272b", "#f4f4f6"],
  "selection-fill": ["#324e59", "#c9d7de"], "tab-on": ["#3a3c41", "#ffffff"],
  "tab-shadow": ["0 1px 2px rgb(0 0 0 / 0.35)", "0 1px 2px rgb(0 0 0 / 0.1), 0 0 0 1px #d6d6db"],
  "segment-on": ["#4a4c52", "#ffffff"], "chat-user-bg": ["#2e3034", "#f0f0f2"], "composer-bg": ["#26272b", "#ffffff"],
  "composer-shadow": ["0 10px 28px rgb(0 0 0 / 0.35)", "0 8px 24px rgb(0 0 0 / 0.08), 0 1px 2px rgb(0 0 0 / 0.06)"],
  "kbd-bg": ["#35373c", "#f0f0f2"], "kbd-border": ["#45474d", "#cfd0d6"],
  "radius-bubble": ["18px", "18px"], "font-data": ["var(--font-sans)", "var(--font-sans)"],
};

// S-VI-3, S-VI-19
test("mac_tokens_match_appendix_g", () => {
  for (const [theme, actual] of Object.entries(themes)) for (const [name, values] of Object.entries(macTokens)) {
    expect(actual[`--${name}`], `${theme} --${name}`).toBe(values[theme === "dark" ? 0 : 1]);
  }
});

// S-VI-3
test("bundled Geist is the interface font in both themes, with Inter as the first fallback", () => {
  for (const theme of Object.values(themes)) {
    expect(theme["--font-sans"]).toBe('"Geist", "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif');
    expect(theme["--text-interface"]).toBe("13px");
    expect(theme["--text-dense"]).toBe("12px");
    expect(theme["--text-caption"]).toBe("11px");
  }
  expect(base).toMatch(/html\s*\{[^}]*font-optical-sizing:\s*auto/);
});

// S-VI-3
test("inter_subsets_and_licence_are_bundled", () => {
  const assets = import.meta.glob<string>("../assets/fonts/Inter-*.woff2", { query: "?raw", import: "default", eager: true });
  for (const subset of ["latin", "latin-ext", "vietnamese"]) {
    const file = `Inter-${subset}.woff2`;
    expect(assets[`../assets/fonts/${file}`]?.slice(0, 4), file).toBe("wOF2");
    const face = fonts.split("@font-face").find(block => block.includes(file)) ?? "";
    const mono = fonts.split("@font-face").find(block => block.includes(`JetBrainsMono-${subset}.woff2`)) ?? "";
    expect(face).toMatch(/font-family:\s*"Inter"/);
    expect(face).toMatch(/font-weight:\s*100 900/);
    expect(face).toMatch(/font-display:\s*swap/);
    expect(face.match(/unicode-range:\s*([^;]+)/)?.[1]).toBe(mono.match(/unicode-range:\s*([^;]+)/)?.[1]);
  }
  const licences = import.meta.glob<string>("../assets/fonts/OFL-Inter.txt", { query: "?raw", import: "default", eager: true });
  expect(licences["../assets/fonts/OFL-Inter.txt"]).toContain("SIL OPEN FONT LICENSE");
});

// S-VI-3
test("Geist is loaded from its bundled variable face and OFL license", () => {
  const assets = import.meta.glob<string>("../assets/fonts/{Geist-Variable.woff2,OFL.txt}", { query: "?raw", import: "default", eager: true });
  expect(assets["../assets/fonts/Geist-Variable.woff2"]?.slice(0, 4)).toBe("wOF2");
  expect(assets["../assets/fonts/OFL.txt"]).toContain("SIL OPEN FONT LICENSE");
  const face = fonts.split("@font-face").find(block => block.includes("Geist-Variable.woff2")) ?? "";
  expect(face).toMatch(/font-family:\s*"Geist"/);
  expect(face).toMatch(/font-weight:\s*100 900/);
  expect(face).toMatch(/font-display:\s*swap/);
});

describe("P1 design-system palette and compatibility", () => {
  // S-VI-1, S-VI-3
  test("both themes expose the colour and scale values agreed in the design system", () => {
    // S-VI-3: Appendix A plus Appendix G, dark then light; space-separated rgb is the same colour as its rgba notation.
    const specified: Record<string, [string, string]> = {
      "bg-alpha-canvas": ["93%", "97%"], "bg-alpha-shell": ["93%", "97%"], "bg-alpha-card": ["93%", "97%"],
      chrome: ["#0a0b0d", "#eef0f3"], sidebar: ["#0d0e11", "#f6f7f9"], background: ["#101114", "#ffffff"],
      card: ["#16181c", "#f3f4f6"], popover: ["#16181c", "#ffffff"], "dialog-surface": ["#16181c", "#ffffff"],
      "code-surface": ["#0b0c0f", "#f7f8fa"], "hover-fill": ["#1b1d22", "#eaedf0"],
      secondary: ["#1b1d22", "#eaedf0"], muted: ["#1b1d22", "#eaedf0"], accent: ["#1b1d22", "#eaedf0"],
      border: ["#1f2227", "#e3e6ea"], "sidebar-border": ["#1f2227", "#e3e6ea"], "menu-border": ["#1f2227", "#e3e6ea"],
      "dialog-border": ["#1f2227", "#e3e6ea"], "split-divider": ["#1f2227", "#e3e6ea"],
      input: ["#2c3038", "#d0d5db"], "chat-composer-border": ["#2c3038", "#d0d5db"], "control-border": ["#818181", "#7d7d7d"],
      foreground: ["#e6e8eb", "#0f1115"], "card-foreground": ["#e6e8eb", "#0f1115"],
      "popover-foreground": ["#e6e8eb", "#0f1115"], "sidebar-foreground": ["#e6e8eb", "#0f1115"],
      "muted-foreground": ["#a1a7b1", "#4a515b"], "meta-foreground": ["#a1a3ac", "#5f6168"], separator: ["#3a3f48", "#c3c8cf"],
      primary: ["#4cc9f0", "#2bb5e0"], "primary-foreground": ["#04161d", "#04161d"], link: ["#8adcf6", "#05698c"],
      "selection-mark": ["#4cc9f0", "#086c8f"], "sidebar-accent": ["rgb(76 201 240 / 0.09)", "rgb(8 108 143 / 0.07)"],
      ring: ["#4cc9f0", "#086c8f"], "ring-halo": ["rgb(76 201 240 / 0.30)", "rgb(8 108 143 / 0.35)"],
      "agent-working": ["#f2b84b", "#975a03"], "agent-question": ["#ff8a3d", "#dc4c00"],
      "agent-question-text": ["#ff8a3d", "#b33400"], "need-fill": ["#ff8a3d", "#fb923c"], "need-ink": ["#1c0e04", "#1c0e04"],
      "need-surface": ["#14110f", "#fffaf5"], "need-border": ["rgb(255 138 61 / 0.50)", "rgb(234 88 12 / 0.45)"],
      "need-border-soft": ["rgb(255 138 61 / 0.35)", "rgb(234 88 12 / 0.30)"], "need-track": ["rgb(255 138 61 / 0.14)", "rgb(234 88 12 / 0.14)"],
      destructive: ["#f45b5b", "#bc2020"], "destructive-text": ["#ff7a7a", "#bc2020"], "destructive-foreground": ["#1f0606", "#ffffff"],
      "status-success": ["#3fcf8e", "#137039"], "status-warning": ["#f2b84b", "#9a5d06"], "status-warning-text": ["#f2b84b", "#8f5200"],
      "agent-sleeping": ["#7e848f", "#767d89"], "diff-add-bg": ["rgb(63 207 142 / 0.07)", "rgb(21 128 61 / 0.08)"],
      "diff-del-bg": ["rgb(244 91 91 / 0.07)", "rgb(220 38 38 / 0.06)"], "kbd-bg": ["rgb(255 255 255 / 0.06)", "rgb(15 17 21 / 0.04)"],
      "kbd-border": ["rgb(255 255 255 / 0.12)", "rgb(15 17 21 / 0.14)"],
      "shadow-floating": ["0 10px 30px rgba(0,0,0,.35), inset 0 1px 0 rgba(255,255,255,.035)", "0 4px 16px rgba(15,17,21,.06)"],
      "terminal-bg": ["#111113", "#ffffff"], "terminal-fg": ["#d9d9d9", "#1d1d1f"],
      "terminal-selection": ["rgb(76 201 240 / 0.25)", "rgb(8 108 143 / 0.18)"],
    };
    for (const [theme, actual] of Object.entries(themes)) {
      for (const [name, values] of Object.entries({ ...specified, ...macTokens })) expect(actual[`--${name}`], `${theme} --${name}`).toBe(values[theme === "dark" ? 0 : 1]);
      for (const [name, value] of Object.entries({ "--radius-md": "8px", "--chat-max": "46rem", "--h-md": "36px", "--z-tooltip": "90", "--dur-base": "150ms" })) {
        expect(actual[name], `${theme} ${name}`).toBe(value);
      }
    }
  });

  // P9b: the P1 compatibility aliases are gone; nothing may define or read them again (C10 tokens only)
  test("no legacy alias tokens are defined or used", () => {
    const legacy = ["canvas", "surface", "shell", "bg2", "bg3", "hover", "line", "line-strong", "text", "sub", "faint", "ok", "ok-soft", "warn", "warn-soft", "bad", "bad-soft", "org", "org-soft", "term", "termtext", "shadow", "r", "mono", "blue", "blue-soft", "acc", "acc-hover", "on-acc", "bub", "branch", "badge", "unread"];
    for (const palette of Object.values(themes)) for (const name of legacy) expect(palette[`--${name}`], name).toBeUndefined();
    const sources = import.meta.glob<string>(["../**/*.css", "../**/*.tsx", "!../**/*.test.tsx"], { query: "?raw", import: "default", eager: true });
    const used = new RegExp(`var\\(--(${legacy.join("|")})\\)`);
    for (const [file, text] of Object.entries(sources)) expect(used.test(text), file).toBe(false);
  });

  // S-VI-1, S-GL-9: primary is an action fill; feature text and marks need link or selection-mark.
  test("feature CSS never uses the primary fill as ink or a state edge", () => {
    const sources = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });
    const ink = /(?:^|[;{}])\s*(color|stroke|fill|border-color|outline(?:-[\w]+)?)\s*:\s*([^;{}]*var\(\s*--primary\s*(?:,|\))[^;{}]*)/g;
    const violations = Object.entries(sources).filter(([file]) => file !== "../ui/primitives.css").flatMap(([file, css]) =>
      [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(ink)].map(([, property, value]) => `${file}: ${property}: ${value!.trim()}`),
    );
    expect(violations).toEqual([]);
  });

  test("body, placeholders, selection and global focus use accessible semantic colours", () => {
    expect(base).toMatch(/font:\s*400 var\(--text-interface\)\/18px var\(--font-sans\)/);
    expect(base).toMatch(/letter-spacing:\s*0\.01em/);
    expect(base).toMatch(/::placeholder\s*\{[^}]*color:\s*var\(--muted-foreground\)/);
    expect(base).toMatch(/outline:\s*2px solid var\(--ring\)/);
    expect(base).toContain("var(--link) 25%");
    expect(html).toContain('name="color-scheme" content="light dark"');
    expect(html).toContain('rel="icon"');
  });

  test("text, placeholders, state, control edges and focus pairs meet WCAG in both themes", () => {
    // the full table, with selected, hovered and tinted rows and see-through surfaces, is in a11y.test.tsx (S-GL-9)
    const pairs: [string, string[], number][] = [
      ["foreground", ["background", "card", "sidebar"], 4.5],
      ["muted-foreground", ["background", "card", "muted", "sidebar", "sidebar-accent"], 4.5],
      ["primary-foreground", ["primary"], 4.5], ["destructive", ["card"], 4.5],
      ["sidebar-accent-foreground", ["sidebar-accent"], 4.5],
      ["destructive-foreground", ["destructive"], 4.5], ["status-success", ["card", "sidebar"], 4.5],
      ["status-warning-text", ["card"], 4.5], ["agent-working", ["card", "sidebar"], 4.5],
      ["agent-question", ["card", "sidebar"], 3], ["agent-question-text", ["card"], 4.5],
      ["link", ["card"], 4.5], ["agent-question", ["card"], 3],
      ["ring", ["background", "card", "sidebar"], 3], ["control-border", ["background", "card", "sidebar"], 3],
    ];
    for (const theme of ["light", "dark"] as const) for (const [fg, backgrounds, threshold] of pairs) for (const bg of backgrounds) {
      expect(contrast(`--${fg}`, `--${bg}`, themeTokens(theme)), `${theme}: ${fg} on ${bg}`).toBeGreaterThanOrEqual(threshold);
    }
  });

  // S-VI-3
  test("fonts_bundle_mono_with_licence", () => {
    expect(themes.light["--font-mono"]).toBe('"JetBrains Mono", "Cascadia Mono", Consolas, ui-monospace, monospace');
    const assets = import.meta.glob<string>("../assets/fonts/JetBrainsMono-*.woff2", { query: "?raw", import: "default", eager: true });
    for (const subset of ["latin", "latin-ext", "vietnamese"]) {
      const file = `JetBrainsMono-${subset}.woff2`;
      const bytes = assets[`../assets/fonts/${file}`];
      expect(bytes, file).toBeDefined();
      expect(bytes?.slice(0, 4)).toBe("wOF2");
      const face = fonts.split("@font-face").find(block => block.includes(file)) ?? "";
      expect(face).toMatch(/font-family:\s*"JetBrains Mono"/);
      expect(face).toMatch(/font-weight:\s*100 800/);
      expect(face).toMatch(/font-display:\s*swap/);
      expect(face).toMatch(/unicode-range:\s*U\+/);
    }
    const licences = import.meta.glob<string>("../assets/fonts/OFL-JetBrainsMono.txt", { query: "?raw", import: "default", eager: true });
    expect(licences["../assets/fonts/OFL-JetBrainsMono.txt"]).toContain("SIL OPEN FONT LICENSE");
  });

  // S-VI-3
  test("ligatures_are_off", () => {
    expect(base).toMatch(/html\s*\{[^}]*font-variant-ligatures:\s*none/);
    expect(base).toMatch(/\.num\s*\{[^}]*font-variant-numeric:\s*tabular-nums/);
  });

  // S-VI-7
  test("terminal_palette_matches_appendix_a", () => {
    const ansi = {
      black: "#16181c", brightBlack: "#6b717c", red: "#f26d6d", brightRed: "#f26d6d", green: "#4fd08f", brightGreen: "#4fd08f",
      yellow: "#f2c25b", brightYellow: "#f2c25b", blue: "#6cb6ff", brightBlue: "#6cb6ff", magenta: "#c9a7ff", brightMagenta: "#c9a7ff",
      cyan: "#4cc9f0", brightCyan: "#4cc9f0", white: "#d7dae0", brightWhite: "#f3f4f6", cursor: "#d9d9d9", selectionBackground: "rgb(76 201 240 / 0.25)",
    };
    const previous = document.documentElement.dataset.theme;
    try {
      for (const theme of ["dark"]) {
        document.documentElement.dataset.theme = theme;
        expect(terminalTheme(SETTINGS_BLOCK_DEFAULTS.terminal)).toMatchObject({ ...ansi, background: "#111113", foreground: "#d9d9d9" });
        expect(terminalTheme({ ...SETTINGS_BLOCK_DEFAULTS.terminal, color_overrides: { red: "#123456" } }).red).toBe("#123456");
      }
    } finally {
      if (previous === undefined) delete document.documentElement.dataset.theme;
      else document.documentElement.dataset.theme = previous;
    }
  });
});
