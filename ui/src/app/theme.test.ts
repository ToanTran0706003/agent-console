import { expect, test, vi } from "vitest";
import { applyTheme, resolveTheme } from "./theme";

// S-GL-2
test("resolveTheme", () => {
  expect(resolveTheme("light", true)).toBe("light");
  expect(resolveTheme("system", true)).toBe("dark");
  expect(resolveTheme("system", false)).toBe("light");
});
test("system_theme_follows_media_query", () => {
  let listener: ((e: { matches: boolean }) => void) | undefined;
  const mql = { matches: false, addEventListener: (_: string, l: typeof listener) => { listener = l; }, removeEventListener: vi.fn() };
  vi.stubGlobal("matchMedia", () => mql);
  const off = applyTheme("system");
  expect(document.documentElement.dataset.theme).toBe("light");
  listener!({ matches: true });
  expect(document.documentElement.dataset.theme).toBe("dark");
  off();
  expect(mql.removeEventListener).toHaveBeenCalled();
});
