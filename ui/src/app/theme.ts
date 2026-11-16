import type { Theme } from "../bindings/Theme";

export function resolveTheme(theme: Theme, prefersDark: boolean): "light" | "dark" {
  if (theme === "system") return prefersDark ? "dark" : "light";
  return theme;
}

/**
 * Put the theme on `<html data-theme>`. With `system` it follows the OS live; the returned function
 * stops following.
 */
export function applyTheme(theme: Theme): () => void {
  const root = document.documentElement;
  if (theme !== "system") {
    root.dataset.theme = resolveTheme(theme, false);
    return () => {};
  }
  const query = window.matchMedia("(prefers-color-scheme: dark)");
  const follow = (e: { matches: boolean }) => {
    root.dataset.theme = resolveTheme("system", e.matches);
  };
  follow(query);
  query.addEventListener("change", follow);
  return () => query.removeEventListener("change", follow);
}
