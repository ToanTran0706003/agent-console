// One file for the store, `flash()` and `<Flash />`. The plan's `flash.ts` + `Flash.tsx` differ only in
// case, so on Windows the resolver and TypeScript (TS1261) read both as the same path: always import
// this module as "ui/flash".
import { create } from "zustand";
import { resetters } from "../state/registry";
import "./flash.css";

/** The message `<Flash />` shows, or `null`. */
export const useFlash = create<{ text: string | null }>()(() => ({ text: null }));

const SHOW_MS = 2600;
let hideTimer: ReturnType<typeof setTimeout> | undefined;

/** Show a short message at the bottom of the window for 2.6 s (copied, deleted, an error from a command). */
export function flash(text: string): void {
  clearTimeout(hideTimer);
  useFlash.setState({ text });
  hideTimer = setTimeout(() => useFlash.setState({ text: null }), SHOW_MS);
}

resetters.push(() => {
  clearTimeout(hideTimer);
  useFlash.setState({ text: null });
});

/** Mount once. Announces the latest `flash()` message politely and removes it after 2.6 s. */
export function Flash() {
  const text = useFlash(s => s.text);
  return text === null ? null : (
    <div className="flash" role="status" aria-live="polite">
      {text}
    </div>
  );
}
