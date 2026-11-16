import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { anyOpen } from "./overlay";

export type HotkeyOptions = {
  /** Fire while an input, textarea, select or editable element has focus. Default: no. */
  allowInInput?: boolean;
  /** Fire while a dialog, menu or palette is open. Default: no. */
  allowWithOverlay?: boolean;
  /** `false` switches the shortcut off without unregistering it. */
  enabled?: boolean;
};

type Combo = { mod: boolean; shift: boolean; alt: boolean; key: string };
type Entry = { combo: Combo; latest: { current: { handler: (e: KeyboardEvent) => void; opts: HotkeyOptions } } };

/** "mod+k", "shift+f10", "escape", "j": lowercase, `+`-joined, modifiers first. `mod` is Ctrl or Meta. */
function parse(combo: string): Combo {
  const parts = combo.toLowerCase().split("+");
  const key = parts.pop() ?? "";
  return { mod: parts.includes("mod"), shift: parts.includes("shift"), alt: parts.includes("alt"), key };
}

function matches(c: Combo, e: KeyboardEvent): boolean {
  if (e.key.toLowerCase() !== c.key) return false;
  if ((e.ctrlKey || e.metaKey) !== c.mod || e.altKey !== c.alt) return false;
  if (c.shift) return e.shiftKey;
  // A plain letter matches in either case (Shift and Caps Lock only change it); anything else must not carry Shift.
  return (/^[a-z]$/.test(c.key) && !c.mod && !c.alt) || !e.shiftKey;
}

const TYPING = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';
const entries: Entry[] = [];

// One listener for the whole app, on the capture phase so no component can swallow a shortcut first.
function onKeyDown(e: KeyboardEvent) {
  if (e.isComposing) return; // an IME (Telex, VNI) is still composing this key
  const overlay = anyOpen();
  const typing = e.target instanceof Element && e.target.closest(TYPING) !== null;
  // The handler registered last gets the key first, and the first one that takes it ends the search.
  for (const { combo, latest } of [...entries].reverse()) {
    const { handler, opts } = latest.current;
    if (opts.enabled === false) continue;
    if (overlay && !opts.allowWithOverlay) continue;
    if (typing && !opts.allowInInput) continue;
    if (!matches(combo, e)) continue;
    e.preventDefault();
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
  const parsed = useMemo(() => parse(combo), [combo]);
  useEffect(() => {
    const entry: Entry = { combo: parsed, latest };
    entries.push(entry);
    if (entries.length === 1) window.addEventListener("keydown", onKeyDown, true);
    return () => {
      entries.splice(entries.indexOf(entry), 1);
      if (entries.length === 0) window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [parsed]);
}
