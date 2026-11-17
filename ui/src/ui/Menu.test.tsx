import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Menu, type MenuItem } from "./Menu";

// S-SB-10, S-GL-5
test("keyboard navigation, two-step confirm, escape closes", async () => {
  const del = vi.fn(); const pin = vi.fn(); const close = vi.fn();
  render(<Menu label="Session" point={{ x: 10, y: 10 }} onClose={close} items={[
    { kind: "item", label: "Pin", onSelect: pin },
    { kind: "sep" },
    { kind: "item", label: "Delete…", danger: true, confirmLabel: "Click again to delete", onSelect: del },
  ]} />);
  expect(screen.getByRole("menuitem", { name: "Pin" })).toHaveFocus();
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(del).not.toHaveBeenCalled();
  expect(screen.getByRole("menuitem", { name: "Click again to delete" })).toBeInTheDocument();
  await userEvent.keyboard("{Enter}");
  expect(del).toHaveBeenCalledTimes(1);
  expect(close).toHaveBeenCalled();
});

// Extras beyond the plan (before the clamp test, which changes the window size for the rest of the file).
function anchorButton() {
  const anchor = document.createElement("button");
  document.body.append(anchor);
  return anchor;
}
const one: MenuItem[] = [{ kind: "item", label: "A", onSelect: () => {} }];

// S-SB-10
test("a press outside closes the menu; a press on its anchor is left to the anchor", async () => {
  const anchor = anchorButton();
  const close = vi.fn();
  render(<Menu label="m" anchor={anchor} onClose={close} items={one} />);
  await userEvent.click(anchor);
  expect(close).not.toHaveBeenCalled();
  await userEvent.click(document.body);
  expect(close).toHaveBeenCalled();
  anchor.remove();
});
// S-SB-10
test("escape closes the menu and gives focus back to the anchor", async () => {
  const anchor = anchorButton();
  const close = vi.fn();
  render(<Menu label="m" anchor={anchor} onClose={close} items={one} />);
  await userEvent.keyboard("{Escape}");
  expect(close).toHaveBeenCalled();
  expect(anchor).toHaveFocus();
  anchor.remove();
});
test("selecting an item runs it and closes, keepOpen stays, radio items say which one is checked", async () => {
  const close = vi.fn();
  const pick = vi.fn();
  const toggle = vi.fn();
  render(<Menu label="m" point={{ x: 0, y: 0 }} onClose={close} items={[
    { kind: "head", label: "Group by" },
    { kind: "item", label: "Project", checked: true, keepOpen: true, onSelect: toggle },
    { kind: "item", label: "Status", checked: false, onSelect: pick },
  ]} />);
  expect(screen.getByRole("menuitemradio", { name: "Project" })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByRole("menuitemradio", { name: "Status" })).toHaveAttribute("aria-checked", "false");
  await userEvent.click(screen.getByRole("menuitemradio", { name: "Project" }));
  expect(toggle).toHaveBeenCalledTimes(1);
  expect(close).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("menuitemradio", { name: "Status" }));
  expect(pick).toHaveBeenCalledTimes(1);
  expect(close).toHaveBeenCalled();
});
test("arrow up wraps to the last item, Home and End jump, a custom node is rendered", async () => {
  render(<Menu label="m" point={{ x: 0, y: 0 }} onClose={() => {}} items={[
    { kind: "item", label: "One", onSelect: () => {} },
    { kind: "custom", node: <button>swatch</button> },
    { kind: "item", label: "Two", onSelect: () => {} },
    { kind: "item", label: "Three", onSelect: () => {} },
  ]} />);
  expect(screen.getByRole("button", { name: "swatch" })).toBeInTheDocument();
  await userEvent.keyboard("{ArrowUp}");
  expect(screen.getByRole("menuitem", { name: "Three" })).toHaveFocus();
  await userEvent.keyboard("{Home}");
  expect(screen.getByRole("menuitem", { name: "One" })).toHaveFocus();
  await userEvent.keyboard("{End}");
  expect(screen.getByRole("menuitem", { name: "Three" })).toHaveFocus();
});
test("focus leaving the menu closes it", () => {
  const close = vi.fn();
  render(<><input aria-label="outside" /><Menu label="m" point={{ x: 0, y: 0 }} onClose={close} items={one} /></>);
  screen.getByLabelText("outside").focus();
  expect(close).toHaveBeenCalled();
});

test("placement above puts the menu over its anchor (the status bar is at the bottom of the window); below is the default", () => {
  const anchor = anchorButton();
  anchor.getBoundingClientRect = () => new DOMRect(100, 500, 60, 24);
  const height = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(120);
  try {
    const { unmount } = render(<Menu label="m" anchor={anchor} placement="above" onClose={() => {}} items={one} />);
    expect(screen.getByRole("menu").style.top).toBe("376px"); // 500 - 120 - 4
    expect(screen.getByRole("menu").style.left).toBe("100px");
    unmount();
    render(<Menu label="m" anchor={anchor} onClose={() => {}} items={one} />);
    expect(screen.getByRole("menu").style.top).toBe("528px"); // 524 + 4
  } finally {
    height.mockRestore();
    anchor.remove();
  }
});

test("menu_clamps_to_viewport", () => {
  Object.defineProperty(window, "innerWidth", { value: 800, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: 600, configurable: true });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { get: () => 200, configurable: true });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { get: () => 100, configurable: true });
  render(<Menu label="m" point={{ x: 790, y: 590 }} onClose={() => {}} items={[{ kind: "item", label: "A", onSelect: () => {} }]} />);
  const el = screen.getByRole("menu");
  expect(el.style.left).toBe("592px");   // min(790, 800 - 200 - 8)
  expect(el.style.top).toBe("492px");    // min(590, 600 - 100 - 8)
});

// S-SB-10: flipping must leave the trigger's row unobscured.
test("P7 anchored menu flips above instead of clamping across the trigger", () => {
  const anchor = anchorButton();
  anchor.getBoundingClientRect = () => new DOMRect(100, 540, 60, 28);
  const height = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(120);
  try {
    render(<Menu label="m" anchor={anchor} onClose={() => {}} items={one} />);
    expect(screen.getByRole("menu").style.top).toBe("416px");
  } finally { height.mockRestore(); anchor.remove(); }
});

test("P7 context menus with a visible anchor stay outside its row and follow it on resize", () => {
  const anchor = anchorButton();
  let top = 100;
  anchor.getBoundingClientRect = () => new DOMRect(100, top, 60, 28);
  try {
    render(<Menu label="m" anchor={anchor} point={{ x: 120, y: 110 }} onClose={() => {}} items={one} />);
    expect(screen.getByRole("menu").style.top).toBe("132px");
    top = 140;
    fireEvent(window, new Event("resize"));
    expect(screen.getByRole("menu").style.top).toBe("172px");
  } finally { anchor.remove(); }
});

test("P7 separates destructive items last, skips disabled items and exposes descriptions", async () => {
  render(<Menu label="m" onClose={() => {}} items={[
    { kind: "item", label: "Delete", danger: true, onSelect: () => {} },
    { kind: "item", label: "Unavailable", disabled: true, onSelect: () => {} },
    { kind: "item", label: "Current", description: "Current branch", checked: true, onSelect: () => {} },
  ]} />);
  const menu = screen.getByRole("menu");
  expect(menu.lastElementChild).toHaveTextContent("Delete");
  expect(menu.lastElementChild?.previousElementSibling).toHaveAttribute("role", "separator");
  expect(screen.getByRole("menuitem", { name: "Unavailable" })).toBeDisabled();
  expect(screen.getByRole("menuitemradio", { name: /Current/ })).toHaveFocus();
  expect(screen.getByText("Current branch").tagName).toBe("SMALL");
  expect(menu.querySelector("svg")).toHaveAttribute("width", "15");
});
