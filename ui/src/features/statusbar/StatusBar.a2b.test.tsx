import { screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { renderWithApi } from "../../test/render";
import { StatusBar } from "./StatusBar";
import css from "./statusbar.css?raw";
import baseCss from "../../styles/base.css?raw";

// S-ST-1, S-SH-2, S-VI-6 — the separator stays inside the 24px border-box footer.
test("status bar includes its separator in 24px and root document cannot scroll", () => {
  const bar = css.match(/\.statusbar\s*\{([^}]+)\}/)?.[1] ?? "";
  expect(bar).toMatch(/height:\s*24px/);
  expect(bar).toMatch(/border-top:\s*1px solid var\(--border\)/);
  expect(baseCss).toMatch(/\*::after\s*\{[^}]*box-sizing:\s*border-box/s);
  expect(baseCss).toMatch(/html,\s*body\s*\{[^}]*overflow:\s*hidden/s);
  expect(css.match(/@keyframes usage-enter[^]*$/)?.[0]).not.toContain("translateY");
});

// S-ST-1, S-SB-10 — A16: focus on opening/closing usage must never scroll the document.
test.each(["Claude", "Codex"])("%s usage focuses the menu and restores the chip without scrolling", async provider => {
  const original = HTMLElement.prototype.focus;
  const focus = vi.spyOn(HTMLElement.prototype, "focus").mockImplementation(function (this: HTMLElement, options?: FocusOptions) {
    return original.call(this, options);
  });
  try {
    const { user } = renderWithApi(<StatusBar />);
    const chip = await screen.findByRole("button", { name: new RegExp(`tài khoản ${provider}`) });
    await user.click(chip);
    const menu = await screen.findByRole("menu");
    expect(menu).toContainElement(document.activeElement as HTMLElement);
    const menuFocus = focus.mock.calls.findIndex((_, i) => menu.contains(focus.mock.contexts[i] as Node));
    expect(focus.mock.calls[menuFocus]?.[0]).toEqual({ preventScroll: true });
    focus.mockClear();
    await user.keyboard("{Escape}");
    expect(chip).toHaveFocus();
    expect(focus).toHaveBeenCalledWith({ preventScroll: true });
  } finally {
    focus.mockRestore();
  }
});

// S-ST-1 — A16: preventing document scroll must still reveal focus inside a tall popover.
test("opening a tall usage popover scrolls only its own content to reveal focus", async () => {
  const original = HTMLElement.prototype.getBoundingClientRect;
  const bounds = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.getAttribute("role") === "menu") return new DOMRect(8, 8, 288, 480);
    if (this.getAttribute("role") === "menuitemradio") return new DOMRect(16, 600, 264, 26);
    return original.call(this);
  });
  try {
    const { user } = renderWithApi(<StatusBar />);
    await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
    const menu = await screen.findByRole("menu");
    expect(menu.scrollTop).toBe(138);
  } finally {
    bounds.mockRestore();
  }
});
