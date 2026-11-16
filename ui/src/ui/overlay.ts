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
