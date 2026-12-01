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

// S-RS-23
test.each(["app_first", "terminal_first"] as const)("plain_keys_typed_in_a_terminal_reach_the_terminal: %s", policy => {
  const shortcut = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("1", shortcut);
    useHotkey("a", shortcut);
    useHotkey("escape", shortcut);
    useHotkey("shift+f10", shortcut);
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: policy } }));
  const field = getByLabelText("terminal");
  field.focus();
  for (const key of [{ key: "1", code: "Digit1" }, { key: "a" }, { key: "Escape" },
    { key: "A", shiftKey: true }, { key: "F10", shiftKey: true }]) {
    const event = createEvent.keyDown(field, { ...key, cancelable: true });
    fireEvent(field, event);
    expect(event.defaultPrevented).toBe(false);
  }
  expect(shortcut).not.toHaveBeenCalled();
  expect(terminal).toHaveBeenCalledTimes(5);
});

// S-RS-23: the terminal's own plain key works under either policy; ordinary chords retain their policy.
test.each(["app_first", "terminal_first"] as const)("in_terminal_option_takes_the_terminals_own_plain_key: %s", policy => {
  const own = vi.fn(), chord = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("escape", own, { inTerminal: true });
    useHotkey("mod+k", chord, { inTerminal: true });
    return <div className="xterm" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: policy } }));
  const field = getByLabelText("terminal");
  const escape = createEvent.keyDown(field, { key: "Escape", cancelable: true });
  fireEvent(field, escape);
  expect(own).toHaveBeenCalledTimes(1);
  expect(escape.defaultPrevented).toBe(true);
  expect(terminal).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: "k", ctrlKey: true });
  expect(chord).toHaveBeenCalledTimes(policy === "app_first" ? 1 : 0);
  expect(terminal).toHaveBeenCalledTimes(policy === "terminal_first" ? 1 : 0);
});

// S-RS-23: a saved plain binding is still the shell's, even when its default is a chord.
test("terminal_plain_key_guard_follows_saved_bindings", () => {
  const shortcut = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("mod+k", shortcut);
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  withBindings({ palette: ["j", "Alt+P"] });
  const field = getByLabelText("terminal");
  fireEvent.keyDown(field, { key: "j" });
  expect(shortcut).not.toHaveBeenCalled();
  expect(terminal).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(field, { key: "p", altKey: true });
  expect(shortcut).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(document.body, { key: "j" });
  expect(shortcut).toHaveBeenCalledTimes(2);
});

// S-RS-23: guard, a plain default rebound to a combination still follows terminal policy.
test.each(["app_first", "terminal_first"] as const)("rebound_combinations_keep_terminal_policy: %s", policy => {
  const shortcut = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("a", shortcut);
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: { permission: ["Ctrl+Y"] }, terminal_policy: policy } }));
  fireEvent.keyDown(getByLabelText("terminal"), { key: "y", ctrlKey: true });
  expect(shortcut).toHaveBeenCalledTimes(policy === "app_first" ? 1 : 0);
  expect(terminal).toHaveBeenCalledTimes(policy === "terminal_first" ? 1 : 0);
});

// S-RS-23
test.each(["app_first", "terminal_first"] as const)("ctrl_b_typed_in_a_terminal_reaches_the_terminal: %s", policy => {
  const shortcut = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("mod+b", shortcut);
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: policy } }));
  const field = getByLabelText("terminal");
  field.focus();
  for (const host of ["term-host", "xterm"]) {
    field.parentElement!.className = host;
    for (const key of ["b", "B"]) {
      const event = createEvent.keyDown(field, { key, ctrlKey: true, cancelable: true });
      fireEvent(field, event);
      expect(event.defaultPrevented).toBe(false);
    }
  }
  expect(shortcut).not.toHaveBeenCalled();
  expect(terminal).toHaveBeenCalledTimes(4);
});

// S-RS-23
test.each(["app_first", "terminal_first"] as const)("the_terminal_keeps_ctrl_b_whatever_action_it_is_bound_to: %s", policy => {
  const sidebar = vi.fn(), other = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("mod+b", sidebar, { actionId: "sidebar" });
    useHotkey("mod+k", other, { actionId: "palette" });
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: {
    bindings: { sidebar: ["Ctrl+Shift+B"], palette: ["Ctrl+B"] }, terminal_policy: policy,
  } }));
  const field = getByLabelText("terminal");
  const event = createEvent.keyDown(field, { key: "b", ctrlKey: true, cancelable: true });
  fireEvent(field, event);
  expect(event.defaultPrevented).toBe(false);
  expect(other).not.toHaveBeenCalled();
  expect(terminal).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(field, { key: "B", ctrlKey: true, shiftKey: true });
  expect(sidebar).toHaveBeenCalledTimes(policy === "app_first" ? 1 : 0);
  expect(terminal).toHaveBeenCalledTimes(policy === "terminal_first" ? 2 : 1);
  fireEvent.keyDown(document.body, { key: "b", ctrlKey: true });
  expect(other).toHaveBeenCalledTimes(1);
});

// S-RS-23: only a terminal-owned UI entry may opt in to its reserved Ctrl+B.
test.each(["app_first", "terminal_first"] as const)("in_terminal_option_can_take_its_own_ctrl_b: %s", policy => {
  const own = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("mod+b", own, { inTerminal: true });
    return <div className="xterm" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: policy } }));
  const field = getByLabelText("terminal");
  const ime = createEvent.keyDown(field, { key: "b", ctrlKey: true, isComposing: true, cancelable: true });
  fireEvent(field, ime);
  expect(own).not.toHaveBeenCalled();
  expect(ime.defaultPrevented).toBe(false);
  expect(terminal).toHaveBeenCalledTimes(1);
  const event = createEvent.keyDown(field, { key: "b", ctrlKey: true, cancelable: true });
  fireEvent(field, event);
  expect(own).toHaveBeenCalledTimes(1);
  expect(event.defaultPrevented).toBe(true);
  expect(terminal).toHaveBeenCalledTimes(1);
});

// S-RS-23: Shift, Alt and Meta variants are not the reserved Ctrl+B keydown.
test.each(["app_first", "terminal_first"] as const)("ctrl_b_modifier_variants_keep_terminal_policy: %s", policy => {
  const shortcut = vi.fn(), terminal = vi.fn();
  function Keys() {
    useHotkey("ctrl+shift+b", shortcut);
    useHotkey("ctrl+alt+b", shortcut);
    useHotkey("meta+b", shortcut);
    useHotkey("ctrl+meta+b", shortcut);
    return <div className="term-host" onKeyDown={terminal}><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<Keys />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: policy } }));
  const field = getByLabelText("terminal");
  for (const modifiers of [{ ctrlKey: true, shiftKey: true }, { ctrlKey: true, altKey: true },
    { metaKey: true }, { ctrlKey: true, metaKey: true }]) {
    fireEvent.keyDown(field, { key: "b", ...modifiers });
  }
  expect(shortcut).toHaveBeenCalledTimes(policy === "app_first" ? 4 : 0);
  expect(terminal).toHaveBeenCalledTimes(policy === "terminal_first" ? 4 : 0);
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

// S-GL-6, S-SH-4: a chord that says outsideTerminal never fires while a terminal has focus, whatever the policy: Ctrl Tab is the way out of it
test.each(["app_first", "terminal_first"] as const)("outside_terminal_chords_skip_a_focused_terminal: %s", policy => {
  const fn = vi.fn();
  function TabKey() {
    useHotkey("ctrl+tab", fn, { outsideTerminal: true, allowInInput: true });
    return <div className="term-host"><textarea aria-label="terminal" /></div>;
  }
  const { getByLabelText } = render(<TabKey />);
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: policy } }));
  fireEvent.keyDown(getByLabelText("terminal"), { key: "Tab", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  fireEvent.keyDown(document.body, { key: "Tab", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});

// S-GL-4, S-SH-4: Shift turns the printed bracket into a brace, so these chords go by the physical key
test("bracket_chords_match_by_the_physical_key", () => {
  const next = vi.fn(), previous = vi.fn();
  function Brackets() {
    useHotkey("ctrl+shift+]", next);
    useHotkey("ctrl+shift+[", previous);
    return null;
  }
  render(<Brackets />);
  fireEvent.keyDown(window, { key: "}", code: "BracketRight", ctrlKey: true, shiftKey: true });
  expect(next).toHaveBeenCalledTimes(1);
  expect(previous).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: "{", code: "BracketLeft", ctrlKey: true, shiftKey: true });
  expect(previous).toHaveBeenCalledTimes(1);
  // without Shift it is another chord
  fireEvent.keyDown(window, { key: "]", code: "BracketRight", ctrlKey: true });
  expect(next).toHaveBeenCalledTimes(1);
});
