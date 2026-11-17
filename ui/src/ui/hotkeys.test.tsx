import { createEvent, fireEvent, render } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useHotkey } from "./hotkeys";
import { useOverlayStore } from "./overlay";

function Probe({ fn, opts }: { fn: () => void; opts?: Parameters<typeof useHotkey>[2] }) {
  useHotkey("mod+n", fn, opts);
  useHotkey("j", fn, opts);
  return <input aria-label="field" />;
}

test("fires on ctrl and on any letter case", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  fireEvent.keyDown(window, { key: "J", shiftKey: true });
  expect(fn).toHaveBeenCalledTimes(2);
});
// S-GL-4
test("hotkeys_blocked_while_overlay_open", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  useOverlayStore.getState().openOverlay("dlg");
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  useOverlayStore.getState().closeOverlay("dlg");
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});
// S-GL-4
test("hotkeys_ignored_in_inputs", () => {
  const fn = vi.fn();
  const { getByLabelText } = render(<Probe fn={fn} />);
  fireEvent.keyDown(getByLabelText("field"), { key: "j" });
  expect(fn).not.toHaveBeenCalled();
});

// Extras beyond the plan.
test("the handler registered last takes the key, and only one runs", () => {
  const first = vi.fn();
  const second = vi.fn();
  function Two() {
    useHotkey("escape", first);
    useHotkey("escape", second);
    return null;
  }
  render(<Two />);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(second).toHaveBeenCalledTimes(1);
  expect(first).not.toHaveBeenCalled();
});
test("modifiers must match: ctrl+shift+n is not mod+n, plain n is not ctrl+n, meta counts as mod", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  fireEvent.keyDown(window, { key: "n", ctrlKey: true, shiftKey: true });
  fireEvent.keyDown(window, { key: "n" });
  fireEvent.keyDown(window, { key: "j", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: "n", metaKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});
test("options: enabled false, allowInInput, allowWithOverlay", () => {
  const off = vi.fn();
  const typing = vi.fn();
  const behind = vi.fn();
  function Opts() {
    useHotkey("a", off, { enabled: false });
    useHotkey("b", typing, { allowInInput: true });
    useHotkey("c", behind, { allowWithOverlay: true });
    return <input aria-label="field" />;
  }
  const { getByLabelText } = render(<Opts />);
  fireEvent.keyDown(window, { key: "a" });
  expect(off).not.toHaveBeenCalled();
  fireEvent.keyDown(getByLabelText("field"), { key: "b" });
  expect(typing).toHaveBeenCalledTimes(1);
  useOverlayStore.getState().openOverlay("dlg");
  fireEvent.keyDown(window, { key: "c" });
  useOverlayStore.getState().closeOverlay("dlg");
  expect(behind).toHaveBeenCalledTimes(1);
});
test("a handled key is default-prevented, an unmatched one is not, and nothing fires after unmount", () => {
  const fn = vi.fn();
  const { unmount } = render(<Probe fn={fn} />);
  const handled = createEvent.keyDown(window, { key: "n", ctrlKey: true, cancelable: true });
  fireEvent(window, handled);
  const other = createEvent.keyDown(window, { key: "x", ctrlKey: true, cancelable: true });
  fireEvent(window, other);
  expect(handled.defaultPrevented).toBe(true);
  expect(other.defaultPrevented).toBe(false);
  unmount();
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});
test("keys that belong to an IME composition are ignored", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  fireEvent.keyDown(window, { key: "n", ctrlKey: true, isComposing: true });
  expect(fn).not.toHaveBeenCalled();
});
