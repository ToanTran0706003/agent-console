import { create } from "zustand";
import { resetters } from "./registry";

// S-SH-5 (M20-T28): the navigation history behind the title bar's back and forward buttons. RED stage: nothing is recorded yet.

/** At most this many visits are kept; the oldest go first. */
export const MAX_HISTORY = 50;

/** The index to move to from `cursor` in the direction `delta`, skipping the entries that are not live; null when there is none. */
export function findTarget(_history: readonly string[], _cursor: number, _delta: -1 | 1, _isLive: (id: string) => boolean): number | null {
  return null;
}

type NavStore = {
  /** The sessions visited, oldest first, no two equal neighbours. */
  history: string[];
  /** The index of the entry that is shown now, -1 before the first visit. */
  cursor: number;
  /** A visit: drops the entries after the cursor, then appends. A visit to the entry already shown is no visit. */
  push(id: string): void;
  /** Moves the cursor to the nearest live entry in the direction `delta`, drops the dead ones it passed, returns that session or null. */
  step(delta: -1 | 1, isLive: (id: string) => boolean): string | null;
  reset(): void;
};

export const useNav = create<NavStore>()(set => ({
  history: [],
  cursor: -1,
  push: () => {},
  step: () => null,
  reset: () => set({ history: [], cursor: -1 }),
}));

resetters.push(() => useNav.getState().reset());
