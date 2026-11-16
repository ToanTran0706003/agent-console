import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";
import { setLanguage } from "../i18n";

// jsdom has no matchMedia and `applyTheme("system")` needs one. A test can replace it with vi.stubGlobal.
if (!window.matchMedia) {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    configurable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    }),
  });
}

// `globals: false` turns off Testing Library's automatic cleanup, so do it here. Every test also
// starts in the default language unless its own `beforeEach` picks another.
afterEach(() => {
  cleanup();
  setLanguage("vi");
});
