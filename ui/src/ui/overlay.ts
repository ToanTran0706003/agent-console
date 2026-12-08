import { create } from "zustand";
import { resetters } from "../state/registry";

type OverlayState = {
  /** Ids of the dialogs, menus and palettes on screen, in the order they opened. */
  open: Set<string>;
  openOverlay(id: string): void;
  closeOverlay(id: string): void;
  anyOpen(): boolean;
  reset(): void;
};

/** An overlay registers itself here while it is mounted; shortcuts stay silent while any is open (S-GL-4). */
export const useOverlayStore = create<OverlayState>()((set, get) => ({
  open: new Set(),
  openOverlay: id => set(s => ({ open: new Set(s.open).add(id) })),
  closeOverlay: id =>
    set(s => {
      const open = new Set(s.open);
      open.delete(id);
      return { open };
    }),
  anyOpen: () => get().open.size > 0,
  reset: () => set({ open: new Set() }),
}));

resetters.push(() => useOverlayStore.getState().reset());

// For callers outside React.
export const open = (id: string) => useOverlayStore.getState().openOverlay(id);
export const close = (id: string) => useOverlayStore.getState().closeOverlay(id);
export const anyOpen = () => useOverlayStore.getState().anyOpen();

/** True for the overlay opened last: the only one Esc or Tab may act on when overlays are stacked. */
export const isTopOverlay = (id: string) => [...useOverlayStore.getState().open].at(-1) === id;

/**
 * Call when a menu, dialog or tooltip leaves the page (a layout effect's cleanup). Its owner unmounts it at once, so
 * focus, Esc and the accessibility tree move on at once; a copy that only the eye sees (`aria-hidden`, `inert`, no ids)
 * plays the `[data-closing]` exit animation of its stylesheet and is removed when that animation ends. No copy when
 * the user asks for reduced motion or when no exit animation applies.
 */
export function leaveClosingCopy(el: HTMLElement | null) {
  if (!el || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const copy = el.cloneNode(true) as HTMLElement;
  const from = [el, ...el.querySelectorAll<HTMLElement>("*")];
  const to = [copy, ...copy.querySelectorAll<HTMLElement>("*")];
  const scrolled = from.flatMap((node, i) => (node.scrollTop ? [[to[i]!, node.scrollTop] as const] : []));
  from.forEach((node, i) => {
    const twin = to[i]!;
    twin.removeAttribute("id");
    // a clone has the fields' first values, not what was typed
    if ((node instanceof HTMLInputElement && node.type !== "file") || node instanceof HTMLTextAreaElement || node instanceof HTMLSelectElement) {
      (twin as typeof node).value = node.value;
      if (node instanceof HTMLInputElement) (twin as HTMLInputElement).checked = node.checked;
    }
  });
  copy.dataset.closing = "";
  copy.setAttribute("aria-hidden", "true");
  copy.setAttribute("inert", "");
  queueMicrotask(() => {
    // StrictMode runs a new effect's cleanup once on mount; the element stays, so nothing closed
    if (el.isConnected) return;
    document.body.append(copy);
    for (const [node, top] of scrolled) node.scrollTop = top;
    if (getComputedStyle(copy).animationName === "none") return copy.remove();
    const done = (event: Event) => { if (event.target === copy) copy.remove(); };
    copy.addEventListener("animationend", done);
    copy.addEventListener("animationcancel", done);
    // A hidden or minimised window may never report the end. ponytail: a fixed bound well past every exit (140 ms);
    // removing twice is a no-op, so the timer needs no clearing. Read the duration from CSS if an exit ever nears it.
    setTimeout(() => copy.remove(), 1000);
  });
}
