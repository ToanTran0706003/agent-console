import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../../app/App";
import layout from "../../app/layout.css?raw";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";

const KEY = "ac.sidebar.width";
const NAME = "Sidebar width";
const rail = () => document.documentElement.style.getPropertyValue("--sidebar-w");

beforeEach(() => localStorage.clear());

async function ready() {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const result = renderWithApi(<App />, api);
  await screen.findByText("Split view");
  return { ...result, handle: await screen.findByRole("separator", { name: NAME }) };
}

/** A drag from the seam: the pointer goes down at `from` and moves through `to`. */
function drag(handle: HTMLElement, from: number, ...to: number[]) {
  fireEvent.pointerDown(handle, { pointerId: 1, button: 0, clientX: from });
  for (const x of to) fireEvent.pointerMove(handle, { pointerId: 1, clientX: x });
  fireEvent.pointerUp(handle, { pointerId: 1 });
}

// S-RS-18
it("drag_saves_width_once_on_release", async () => {
  const { handle } = await ready();
  const writes = vi.spyOn(Storage.prototype, "setItem");
  const saved = () => writes.mock.calls.filter(([key]) => key === KEY);
  try {
    fireEvent.pointerDown(handle, { pointerId: 1, button: 0, clientX: 272 });
    for (let i = 1; i <= 20; i++) fireEvent.pointerMove(handle, { pointerId: 1, clientX: 272 + i });
    expect(handle).toHaveAttribute("aria-valuenow", "292");
    expect(saved()).toHaveLength(0);
    fireEvent.pointerUp(handle, { pointerId: 1 });
    expect(saved()).toEqual([[KEY, "292"]]);
    fireEvent.lostPointerCapture(handle, { pointerId: 1 });
    expect(saved()).toHaveLength(1);
  } finally { writes.mockRestore(); }
});

// S-SB-12
describe("the sidebar's drag handle", () => {
  // S-RS-18: capture loss and cancellation are also the end of a drag.
  it.each(["pointerCancel", "lostPointerCapture"] as const)("saves once on %s", async end => {
    const { handle } = await ready();
    const writes = vi.spyOn(Storage.prototype, "setItem");
    try {
      fireEvent.pointerDown(handle, { pointerId: 1, button: 0, clientX: 272 });
      fireEvent.pointerMove(handle, { pointerId: 1, clientX: 300 });
      expect(writes.mock.calls.filter(([key]) => key === KEY)).toHaveLength(0);
      fireEvent[end](handle, { pointerId: 1 });
      fireEvent.pointerUp(handle, { pointerId: 1 });
      expect(writes.mock.calls.filter(([key]) => key === KEY)).toEqual([[KEY, "300"]]);
    } finally { writes.mockRestore(); }
  });

  it("is a vertical separator on the sidebar's edge that says its width and its limits", async () => {
    const { handle } = await ready();
    expect(handle).toHaveAttribute("aria-orientation", "vertical");
    expect(handle).toHaveAttribute("aria-valuemin", "220");
    expect(handle).toHaveAttribute("aria-valuemax", "480");
    expect(handle).toHaveAttribute("aria-valuenow", "272");
    expect(handle).toHaveAttribute("tabindex", "0");
    expect(handle.closest(".app")).not.toBeNull();
  });

  it("the arrow keys move the width by 16 px and stop at 220 and 480", async () => {
    const { handle } = await ready();
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(handle).toHaveAttribute("aria-valuenow", "288");
    fireEvent.keyDown(handle, { key: "ArrowLeft" });
    fireEvent.keyDown(handle, { key: "ArrowLeft" });
    expect(handle).toHaveAttribute("aria-valuenow", "256");
    for (let i = 0; i < 10; i++) fireEvent.keyDown(handle, { key: "ArrowLeft" });
    expect(handle).toHaveAttribute("aria-valuenow", "220");
    for (let i = 0; i < 30; i++) fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(handle).toHaveAttribute("aria-valuenow", "480");
  });

  it("dragging follows the pointer from where it went down, clamped to 220 to 480", async () => {
    const { handle } = await ready();
    drag(handle, 272, 300);
    expect(handle).toHaveAttribute("aria-valuenow", "300");
    drag(handle, 300, 20);
    expect(handle).toHaveAttribute("aria-valuenow", "220");
    drag(handle, 220, 900);
    expect(handle).toHaveAttribute("aria-valuenow", "480");
    // a move without a button held is not a drag
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 250 });
    expect(handle).toHaveAttribute("aria-valuenow", "480");
  });

  it("a double click puts the default width back", async () => {
    const { handle } = await ready();
    drag(handle, 272, 400);
    expect(handle).toHaveAttribute("aria-valuenow", "400");
    fireEvent.doubleClick(handle);
    expect(handle).toHaveAttribute("aria-valuenow", "272");
    expect(rail()).toBe("272px");
    expect(localStorage.getItem(KEY)).toBe("272");
  });

  it("is not drawn while the sidebar is collapsed and comes back at the same width", async () => {
    const { handle } = await ready();
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    await userEvent.click(within(screen.getByRole("navigation", { name: "Sidebar" })).getByRole("button", { name: "Collapse" }));
    await waitFor(() => expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed"));
    expect(screen.queryByRole("separator", { name: NAME })).toBeNull();
    await userEvent.click(within(screen.getByRole("navigation", { name: "Sidebar" })).getByRole("button", { name: "Expand" }));
    expect(await screen.findByRole("separator", { name: NAME })).toHaveAttribute("aria-valuenow", "288");
  });

  it("is not drawn while the window is narrow enough to fold the sidebar into its rail", async () => {
    await ready();
    act(() => useUi.setState({ sidebarNarrow: true, sidebarPinnedOpen: false }));
    expect(screen.queryByRole("separator", { name: NAME })).toBeNull();
  });
});

// S-SB-12
describe("the sidebar width", () => {
  it("is written in one place, the --sidebar-w variable the shell grid reads", async () => {
    const { handle } = await ready();
    expect(rail()).toBe("272px");
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(rail()).toBe("288px");
    act(() => useUi.getState().setSidebarWidth(1000));
    expect(rail()).toBe("480px");
    act(() => useUi.getState().setSidebarWidth(10));
    expect(rail()).toBe("220px");
    const css = layout.replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css).toMatch(/\.app\s*\{[^}]*--railw:\s*var\(--sidebar-w,\s*272px\)/);
    // the 60 px rail ignores the dragged width
    expect(css).toMatch(/\.app\.sidebar-collapsed\s*\{[^}]*--railw:\s*60px/);
  });

  it("is saved in the page's storage, not in the settings, and restored at the next start", async () => {
    const first = await ready();
    drag(first.handle, 272, 344);
    expect(localStorage.getItem(KEY)).toBe("344");
    expect(first.api.calls.filter(c => c.name === "settingsSet")).toEqual([]);
    first.unmount();
    const second = await ready();
    expect(second.handle).toHaveAttribute("aria-valuenow", "344");
    expect(rail()).toBe("344px");
  });

  it.each([["9999", "480"], ["12", "220"], ["abc", "272"], ["", "272"], ["300.4", "300"]])("restores the saved %j as %s", async (saved, shown) => {
    localStorage.setItem(KEY, saved);
    const { handle } = await ready();
    expect(handle).toHaveAttribute("aria-valuenow", shown);
  });

  it("still works when the storage refuses to write", async () => {
    const { handle } = await ready();
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = () => { throw new Error("denied"); };
    try {
      fireEvent.keyDown(handle, { key: "ArrowRight" });
      expect(handle).toHaveAttribute("aria-valuenow", "288");
    } finally {
      Storage.prototype.setItem = set;
    }
  });
});
