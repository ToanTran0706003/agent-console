import { useEffect, useLayoutEffect, useRef } from "react";
import { anyOpen } from "./overlay";
import { useSettings } from "../state/settings";
import { comboIdentity, shortcutActions } from "../next/settings/panes/shortcuts/actions";

export type HotkeyOptions = {
  /** Identify a registry action explicitly when resolving its saved binding (also a shortcut without a default chord). */
  actionId?: string;
  /** Fire while an input, textarea, select or editable element has focus. Default: no. */
  allowInInput?: boolean;
  /** A plain key or Ctrl+B handled by the terminal's own UI while the terminal has focus. */
  inTerminal?: boolean;
  /** Fire while a dialog, menu or palette is open. Default: no. */
  allowWithOverlay?: boolean;
  /** Try before ordinary entries; newest first among priority entries. Input and overlay rules still apply. */
  priority?: boolean;
  /** `false` switches the shortcut off without unregistering it. */
  enabled?: boolean;
  /** The chord never fires while a terminal has focus, whatever the policy: S-GL-6 keeps Ctrl+Tab there as the way out of it. */
  outsideTerminal?: boolean;
};

type Combo = { mod: boolean; ctrl: boolean; meta: boolean; shift: boolean; alt: boolean; key: string };
type Entry = { combo: string; latest: { current: { handler: (e: KeyboardEvent) => void; opts: HotkeyOptions } } };

/** "mod+k", "shift+f10", "escape", "j": lowercase, `+`-joined, modifiers first. `mod` is Ctrl or Meta. */
function parse(combo: string): Combo {
  const parts = combo.toLowerCase().split("+");
  const rawKey = parts.pop() ?? "";
  const key = rawKey === "esc" ? "escape" : rawKey === "space" ? " " : rawKey;
  return { mod: parts.includes("mod"), ctrl: parts.includes("ctrl"), meta: parts.includes("meta"), shift: parts.includes("shift"), alt: parts.includes("alt"), key };
}

/** Missing override = default; [] = disabled. Read on keydown so mounted consumers follow changes immediately. */
export function resolveCombo(combo: string, actionId?: string): string[] | null {
  const bindings = useSettings.getState().settings?.shortcuts.bindings;
  // An action id names its own binding: missing = the default combo ("" = none), [] = disabled.
  if (actionId !== undefined) {
    const own = bindings?.[actionId];
    return own ? (own.length ? own : null) : combo ? [combo] : null;
  }
  const identity = comboIdentity(combo);
  const actions = shortcutActions.filter(action => action.defaults.some(value => comboIdentity(value) === identity));
  // Contextual Enter handlers cannot be identified by their default alone (send, reply, palette selection).
  // Preserve them until their owners can supply an action identity; never reroute an unrelated handler.
  if (actions.length > 1) return [combo];
  const action = actions[0];
  const override = action && bindings?.[action.id];
  if (!override) return [combo];
  if (!override.length) return null;
  // A/D and J/K run different handlers: keep the binding slots rather than invoking the last handler for both.
  if (action.defaults.length > 1) {
    const index = action.defaults.findIndex(value => comboIdentity(value) === identity);
    return override[index] ? [override[index]!] : null;
  }
  return override;
}

function matches(c: Combo, e: KeyboardEvent): boolean {
  if (/^[0-9]$/.test(c.key)) {
    // The top row is physical. Use the key value for keypad digits without Alt and events without a physical code.
    const byKey = !e.code || (!e.altKey && /^Numpad[0-9]$/.test(e.code));
    if (byKey ? e.key !== c.key : e.code !== `Digit${c.key}`) return false;
  } else if (c.key === "[" || c.key === "]") {
    // Shift turns the printed `[` into `{` and `]` into `}`, so these two go by the physical key (S-GL-4, S-SH-4).
    // An event without a physical code falls back to the character, with or without Shift.
    const open = c.key === "[";
    if (e.code ? e.code !== (open ? "BracketLeft" : "BracketRight") : e.key !== c.key && e.key !== (open ? "{" : "}")) return false;
  } else if (e.key.toLowerCase() !== c.key) return false;
  if (c.mod ? !(e.ctrlKey || e.metaKey) : e.ctrlKey !== c.ctrl || e.metaKey !== c.meta) return false;
  if (e.altKey !== c.alt) return false;
  if (c.shift) return e.shiftKey;
  // A plain letter matches in either case (Shift and Caps Lock only change it); anything else must not carry Shift.
  return (/^[a-z]$/.test(c.key) && !c.mod && !c.ctrl && !c.meta && !c.alt) || !e.shiftKey;
}

/** Share effective-binding resolution and exact modifier matching with contextual capture listeners. */
export function matchesHotkey(combo: string, event: KeyboardEvent, actionId?: string): boolean {
  return resolveCombo(combo, actionId)?.some(value => matches(parse(value), event)) ?? false;
}

/**
 * The key belongs to an IME (Microsoft Vietnamese Telex, Japanese, Chinese): Enter confirms the composition and Esc cancels
 * it, so neither may send, submit, close or run a shortcut (S-GL-10). Chromium marks such a key `isComposing` while the
 * composition is open. Safari, and some Windows IMEs, end the composition first and leave only keyCode 229 on the key.
 */
export function composing(e: KeyboardEvent | { nativeEvent: KeyboardEvent }): boolean {
  const key = "nativeEvent" in e ? e.nativeEvent : e;
  // A composer records its gesture on the textarea so window capture can see it before React key handlers run.
  const gesture = key.target instanceof HTMLTextAreaElement ? key.target.dataset.imeGesture : undefined;
  return nativeComposing(key) || gesture === "active" || (gesture === "held" && key.repeat);
}

export function nativeComposing(key: KeyboardEvent): boolean {
  return key.isComposing || key.keyCode === 229;
}

/** An inline editor can own physical Escape before app shortcuts handle it. */
export function isLocalEscape(e: KeyboardEvent): boolean {
  return e.key === "Escape" && e.target instanceof Element && e.target.closest("[data-local-escape]") !== null;
}

const TYPING = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';
const entries: Entry[] = [];

// One listener for the whole app, on the capture phase so no component can swallow a shortcut first.
function onKeyDown(e: KeyboardEvent) {
  if (composing(e) || e.defaultPrevented || isLocalEscape(e) || document.querySelector('[data-settings-key-recorder="armed"]')) return;
  const overlay = anyOpen();
  const typing = e.target instanceof Element && e.target.closest(TYPING) !== null;
  const terminal = e.target instanceof Element && e.target.closest(".term-host, .xterm") !== null;
  const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
  const terminalOwned = plain || (e.ctrlKey && e.key.toLowerCase() === "b" && !e.shiftKey && !e.altKey && !e.metaKey);
  if (terminal && !terminalOwned && useSettings.getState().settings?.shortcuts.terminal_policy === "terminal_first") return;
  // Priority entries go first; registration order breaks ties within each group.
  const newest = [...entries].reverse();
  const ordered = [...newest.filter(entry => entry.latest.current.opts.priority),
    ...newest.filter(entry => !entry.latest.current.opts.priority)];
  for (const { combo, latest } of ordered) {
    const { handler, opts } = latest.current;
    if (opts.enabled === false) continue;
    if (overlay && !opts.allowWithOverlay) continue;
    if (terminal && opts.outsideTerminal) continue;
    if (typing && !terminal && !opts.allowInInput) continue;
    if (terminal && terminalOwned && !opts.inTerminal) continue;
    if (!matchesHotkey(combo, e, opts.actionId)) continue;
    e.preventDefault();
    if (terminal) e.stopImmediatePropagation();
    handler(e);
    return;
  }
}

/**
 * Run `handler` when `combo` is pressed. Silent while an overlay is open and while typing in a field
 * unless `opts` says otherwise (Esc closing the overlay itself is done by the overlay, not here).
 */
export function useHotkey(combo: string, handler: (e: KeyboardEvent) => void, opts: HotkeyOptions = {}): void {
  const latest = useRef({ handler, opts });
  useLayoutEffect(() => {
    latest.current = { handler, opts }; // the newest closure runs, without re-registering on every render
  });
  useEffect(() => {
    const entry: Entry = { combo, latest };
    entries.push(entry);
    if (entries.length === 1) window.addEventListener("keydown", onKeyDown, true);
    return () => {
      entries.splice(entries.indexOf(entry), 1);
      if (entries.length === 0) window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [combo]);
}
