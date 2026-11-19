import { act, createEvent, fireEvent, render } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { useHotkey } from "./hotkeys";
import { useOverlayStore } from "./overlay";
import { useSettings } from "../state/settings";
import { defaultSeed } from "../ipc/seed";

afterEach(() => useSettings.getState().reset());

test("priority entries precede ordinary entries, newest first, with normal input and overlay rules", () => {
  const first = vi.fn(), second = vi.fn(), ordinary = vi.fn();
  const priority = { priority: true } as Parameters<typeof useHotkey>[2];
  const view = render(<><Probe fn={first} opts={priority} /><Probe fn={second} opts={priority} />
    <Probe fn={ordinary} opts={{ allowInInput: true }} /></>);
  fireEvent.keyDown(document.body, { key: "j" });
  expect(second).toHaveBeenCalledTimes(1);
  expect(first).not.toHaveBeenCalled();
  expect(ordinary).not.toHaveBeenCalled();
  fireEvent.keyDown(view.getAllByRole("textbox")[0]!, { key: "j" });
  expect(ordinary).toHaveBeenCalledTimes(1);
  act(() => useOverlayStore.getState().openOverlay("dialog"));
  fireEvent.keyDown(document.body, { key: "j" });
  expect(second).toHaveBeenCalledTimes(1);
  expect(ordinary).toHaveBeenCalledTimes(1);
  act(() => useOverlayStore.getState().closeOverlay("dialog"));
});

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

// S-SE-6
test("rebinding the palette is live: the override fires and the default stops without remount", () => {
  const fn = vi.fn();
  function PaletteKey() { useHotkey("mod+k", fn); return null; }
  render(<PaletteKey />);
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: { palette: ["Ctrl+Shift+K", "Alt+P"] }, terminal_policy: "app_first" } }));
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(window, { key: "K", ctrlKey: true, shiftKey: true });
  fireEvent.keyDown(window, { key: "p", altKey: true });
  expect(fn).toHaveBeenCalledTimes(3);
});

// S-SE-6
test("disabled shortcuts never fire; removing the override restores the default", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: { create: [] }, terminal_policy: "app_first" } }));
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  act(() => useSettings.getState().set(defaultSeed().settings));
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});

// S-SE-6
test("terminal policy yields to a focused terminal or takes its shortcut exclusively", () => {
  const fn = vi.fn(), terminal = vi.fn();
  function TerminalKey() {
    useHotkey("mod+k", fn);
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<TerminalKey />);
  const field = getByLabelText("terminal");
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: "terminal_first" } }));
  fireEvent.keyDown(field, { key: "k", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  expect(terminal).toHaveBeenCalledTimes(1);
  act(() => useSettings.getState().set(defaultSeed().settings));
  fireEvent.keyDown(field, { key: "k", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
  expect(terminal).toHaveBeenCalledTimes(1);
});

// S-SE-6
test("an armed recorder suspends app shortcuts, even those allowed in inputs", () => {
  const fn = vi.fn();
  const { getByLabelText } = render(<><Probe fn={fn} opts={{ allowInInput: true }} /><button data-settings-key-recorder="armed">Recorder</button></>);
  fireEvent.keyDown(getByLabelText("field"), { key: "n", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
});

// S-SE-6
test("physical Ctrl and Meta overrides do not alias one another", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: { create: ["Meta+N"] }, terminal_policy: "app_first" } }));
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: "n", metaKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});

// S-SE-6
test("paired shortcuts retain separate handlers for each rebound binding slot", () => {
  const allow = vi.fn(), deny = vi.fn();
  function PermissionKeys() { useHotkey("a", allow); useHotkey("d", deny); return null; }
  render(<PermissionKeys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: { permission: ["Ctrl+Y", "Ctrl+Shift+D"] }, terminal_policy: "app_first" } }));
  fireEvent.keyDown(window, { key: "y", ctrlKey: true });
  expect(allow).toHaveBeenCalledTimes(1);
  expect(deny).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  expect(deny).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(window, { key: "a" });
  fireEvent.keyDown(window, { key: "d" });
  expect(allow).toHaveBeenCalledTimes(1);
  expect(deny).toHaveBeenCalledTimes(1);
});

// S-SE-6
test("ambiguous Enter defaults do not reroute unrelated contextual handlers", () => {
  const select = vi.fn();
  function SelectKey() { useHotkey("enter", select, { allowWithOverlay: true }); return null; }
  render(<SelectKey />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: { send: [] }, terminal_policy: "app_first" } }));
  fireEvent.keyDown(window, { key: "Enter" });
  expect(select).toHaveBeenCalledTimes(1);
});

function ById({ fn, combo, actionId }: { fn: () => void; combo: string; actionId: string }) {
  useHotkey(combo, fn, { actionId, allowInInput: true });
  return null;
}
const withBindings = (bindings: Record<string, string[]>) =>
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings, terminal_policy: "app_first" } }));

// S-GL-4: an action id with a default chord (open-database) keeps it until rebound, [] switches it off
test("an action id with a default chord falls back to it, follows a rebinding and can be disabled", () => {
  const fn = vi.fn();
  render(<ById fn={fn} combo="ctrl+shift+d" actionId="open-database" />);
  withBindings({});
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
  withBindings({ "open-database": ["Alt+D"] });
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  fireEvent.keyDown(window, { key: "d", altKey: true });
  expect(fn).toHaveBeenCalledTimes(2);
  withBindings({ "open-database": [] });
  fireEvent.keyDown(window, { key: "d", altKey: true });
  expect(fn).toHaveBeenCalledTimes(2);
});

// S-GL-4: an action id without a default chord (new Claude session) fires only once the user binds it
test("an action id without a default chord is silent until bound", () => {
  const fn = vi.fn();
  render(<ById fn={fn} combo="" actionId="new-claude-session" />);
  withBindings({});
  fireEvent.keyDown(window, { key: "K", ctrlKey: true, shiftKey: true });
  expect(fn).not.toHaveBeenCalled();
  withBindings({ "new-claude-session": ["Ctrl+Shift+K"] });
  fireEvent.keyDown(window, { key: "K", ctrlKey: true, shiftKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});
