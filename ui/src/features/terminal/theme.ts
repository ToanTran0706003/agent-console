import type { ITheme } from "@xterm/xterm";
import type { TerminalSettings } from "../../bindings/TerminalSettings";

// M20 Appendix A, shared by the terminal renderer and the override pickers.
const ansi = {
  black: "#16181c", red: "#f26d6d", green: "#4fd08f", yellow: "#f2c25b", blue: "#6cb6ff", magenta: "#c9a7ff", cyan: "#4cc9f0", white: "#d7dae0",
  brightBlack: "#6b717c", brightRed: "#f26d6d", brightGreen: "#4fd08f", brightYellow: "#f2c25b", brightBlue: "#6cb6ff", brightMagenta: "#c9a7ff", brightCyan: "#4cc9f0", brightWhite: "#f3f4f6",
};

/** Empty names preserve the existing palette. App appearance is an optional palette; overrides always win. */
export function terminalTheme(settings: TerminalSettings): ITheme {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const light = document.documentElement.dataset.theme === "light";
  const name = light && settings.use_separate_light ? settings.theme_light : settings.theme_dark;
  const surface = name === "app";
  const background = token(surface ? "--background" : "--terminal-bg", "#0b0c0f");
  const foreground = token(surface ? "--foreground" : "--terminal-fg", "#d7dae0");
  return {
    ...ansi, background, foreground, cursor: foreground, cursorAccent: "#000000",
    // The Appendix A terminal palette is identical in both themes; user overrides below still win.
    selectionBackground: token("--terminal-selection", "rgba(76,201,240,.25)"),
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
