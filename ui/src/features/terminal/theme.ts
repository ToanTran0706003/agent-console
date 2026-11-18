import type { ITheme } from "@xterm/xterm";
import type { TerminalSettings } from "../../bindings/TerminalSettings";

// xterm 6's default ANSI palette (browser/Types.ts). These are terminal colour data, shared by the renderer
// and the override pickers so an unset red/green/etc. never misleadingly previews as the foreground colour.
const ansi = {
  black: "#2e3436", red: "#cc0000", green: "#4e9a06", yellow: "#c4a000", blue: "#3465a4", magenta: "#75507b", cyan: "#06989a", white: "#d3d7cf",
  brightBlack: "#555753", brightRed: "#ef2929", brightGreen: "#8ae234", brightYellow: "#fce94f", brightBlue: "#729fcf", brightMagenta: "#ad7fa8", brightCyan: "#34e2e2", brightWhite: "#eeeeec",
};

/** Empty names preserve the existing palette. App appearance is an optional palette; overrides always win. */
export function terminalTheme(settings: TerminalSettings): ITheme {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const light = document.documentElement.dataset.theme === "light";
  const name = light && settings.use_separate_light ? settings.theme_light : settings.theme_dark;
  const surface = name === "app";
  const background = token(surface ? "--background" : "--terminal-bg", "#0a0e14");
  const foreground = token(surface ? "--foreground" : "--terminal-fg", "#d4dae3");
  return {
    ...ansi, background, foreground, cursor: foreground, cursorAccent: "#000000",
    // Retain the pre-settings selection colour in both themes (R8), without depending on legacy aliases.
    selectionBackground: token("--terminal-selection", light ? "#1650f066" : "#4c8dff66"),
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
