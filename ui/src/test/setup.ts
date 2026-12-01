import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { setLanguage } from "../i18n";
// Component unit tests also mount DB children directly, without going through the lazy DbView entry.
import "../i18n/db";

// xterm needs what jsdom lacks (a canvas, matchMedia listeners, a layout), so every test that mounts the Terminal
// tab gets this stand-in. TerminalView.test.tsx mocks the same modules itself, with a mock it can look into.
vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    static strings = { promptLabel: "Terminal input", tooMuchOutput: "Too much output to announce" };
    cols = 80;
    rows = 24;
    options = {};
    parser = { registerOscHandler: () => ({ dispose() {} }), registerCsiHandler: () => ({ dispose() {} }) };
    loadAddon() {}
    registerLinkProvider() { return { dispose() {} }; }
    open() {}
    write() {}
    focus() {}
    reset() {}
    clearTextureAtlas() {}
    dispose() {}
    getSelection() {
      return "";
    }
    attachCustomKeyEventHandler() {}
    onData() {}
    onSelectionChange() {}
    onBell() { return { dispose() {} }; }
    paste() {}
  },
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: class { fit() {} } }));
vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
// A terminal on Auto asks the page once whether it has WebGL2 (terminal.4), and jsdom's canvas would log "Not implemented" for
// every such ask. Here the answer is no, quietly; a test of the GPU renderer replaces this with vi.spyOn.
Object.defineProperty(HTMLCanvasElement.prototype, "getContext", { configurable: true, writable: true, value: () => null });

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

// jsdom has no blob addresses; the picture viewer (S-DT-9) makes one for each picture it shows and lets it go. A test that
// looks at them replaces these with vi.spyOn.
if (!URL.createObjectURL) {
  let made = 0;
  Object.assign(URL, { createObjectURL: () => `blob:test/${++made}`, revokeObjectURL: () => {} });
}

// `globals: false` turns off Testing Library's automatic cleanup, so do it here. Every test also
// starts in the default language unless its own `beforeEach` picks another.
afterEach(() => {
  cleanup();
  setLanguage("vi");
});
