import type { ITheme } from "@xterm/xterm";
import type { TerminalSettings } from "../../bindings/TerminalSettings";

// M20 Appendix A, shared by the terminal renderer and the override pickers.
const ansi = {
  black: "#16181c", red: "#f26d6d", green: "#4fd08f", yellow: "#f2c25b", blue: "#6cb6ff", magenta: "#c9a7ff", cyan: "#4cc9f0", white: "#d7dae0",
  brightBlack: "#6b717c", brightRed: "#f26d6d", brightGreen: "#4fd08f", brightYellow: "#f2c25b", brightBlue: "#6cb6ff", brightMagenta: "#c9a7ff", brightCyan: "#4cc9f0", brightWhite: "#f3f4f6",
};
const lightAnsi = {
  black: "#1d1d1f", brightBlack: "#818383", red: "#c23621", brightRed: "#d9452f",
  green: "#1f9a1e", brightGreen: "#23a822", yellow: "#8f8f1f", brightYellow: "#a3a31f",
  blue: "#492ee1", brightBlue: "#5833ff", magenta: "#b02fb0", brightMagenta: "#c43ac4",
  cyan: "#2a96a1", brightCyan: "#1f9fab", white: "#8a8d94", brightWhite: "#55575e",
};

/** Empty names preserve the existing palette. App appearance is an optional palette; overrides always win. */
export function terminalTheme(settings: TerminalSettings): ITheme {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const light = document.documentElement.dataset.theme === "light";
  const name = light && settings.use_separate_light ? settings.theme_light : settings.theme_dark;
  const surface = name === "app";
  const background = token(surface ? "--background" : "--terminal-bg", light ? "#ffffff" : "#111113");
  const foreground = token(surface ? "--foreground" : "--terminal-fg", light ? "#1d1d1f" : "#d9d9d9");
  return {
    ...(light ? lightAnsi : ansi), background, foreground, cursor: foreground, cursorAccent: background,
    selectionBackground: token("--terminal-selection", light ? "rgb(8 108 143 / 0.18)" : "rgb(76 201 240 / 0.25)"),
    ...settings.color_overrides,
  };
}

export function terminalColour(settings: TerminalSettings, slot: keyof ITheme): string {
  const theme = terminalTheme(settings);
  const value = theme[slot];
  return (typeof value === "string" ? value : theme.foreground!).slice(0, 7);
}

export function terminalSearchDecorations(foreground: string | undefined) {
  const css = getComputedStyle(document.documentElement);
  const match = foreground ?? css.getPropertyValue("--terminal-fg").trim();
  const active = css.getPropertyValue("--link").trim() || match;
  // An outline leaves the terminal's ANSI text and background colours readable.
  return { matchBorder: match, activeMatchBorder: active, matchOverviewRuler: match, activeMatchColorOverviewRuler: active };
}
