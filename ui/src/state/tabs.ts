import { create } from "zustand";
import type { Api } from "../ipc/api";
import { currentApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { resetters } from "./registry";

// S-SH-4 (M20-T27): the open tabs of the title bar. The core keeps them (`tabs_get`, `tabs_set`); this is the copy the window
// draws from. A tab is a session id. The store never imports `useUi`: the caller says which tab has the focus when it saves.

type TabsData = {
  /** The open tabs, in the order of the strip. */
  tabs: string[];
  /** The same ids, the most recently used first (Ctrl Tab). Not saved. */
  recent: string[];
  /** The tabs that are pinned: first in `tabs`, compact, kept by the bulk closes (S-SH-7, M20-T28). Saved with the tabs. */
  pinned: ReadonlySet<string>;
  /** The core's copy has been read (or could not be). */
  loaded: boolean;
};

type TabsStore = TabsData & {
  /**
   * Reads what the last run left, before anything is drawn from it. Resolves with the tab that had the focus, for the caller
   * to open. A tab opened while the read was pending stays, after the restored ones. A read is not a change: nothing is
   * saved. A read that fails shows the error once and leaves no tab.
   */
  load(api: Api): Promise<string | null>;
  /** Adds the tab at the end when it is not there, and makes it the most recent. */
  open(id: string): void;
  /** Removes the tab and returns the one to select next: the right neighbour, else the left one, else null. */
  close(id: string): string | null;
  /** A session was deleted: its tab goes, and nothing is selected for it. */
  remove(id: string): void;
  /** Pins or unpins an open tab: a pinned tab goes to the end of the pinned group, an unpinned one to the start of the others. */
  pin(id: string, on: boolean): void;
  /** Moves a tab to the index `to`, kept inside its own group (pinned or not). */
  move(id: string, to: number): void;
  /** Removes the tabs and returns the one to select: `selected` if it stays, else the nearest kept tab to its right, then to its left, else null. */
  closeMany(ids: string[], selected: string | null): string | null;
  /** Queues a save of the whole state with `focused` as the tab that has the focus. Fire and forget, one after the other. */
  save(focused: string | null): void;
  reset(): void;
};

const initial = (): TabsData => ({ tabs: [], recent: [], pinned: new Set<string>(), loaded: false });

/** The saves run one after the other; a failed one is shown, and the next carries the whole state, so nothing is lost. */
let saves: Promise<void> = Promise.resolve();
/**
 * The read in flight, if any. A save made before it ends waits for it and then carries the merged state: otherwise the first
 * session the user opens at launch would replace what the last run left with a list of one tab.
 */
let reading: Promise<void> | null = null;

export const useTabs = create<TabsStore>()((set, get) => ({
  ...initial(),
  load: api => {
    const run = (async () => {
      let state;
      try {
        state = await api.tabsGet();
      } catch (error) {
        set({ loaded: true });
        flash(describeError(error));
        return null;
      }
      const restored = state.tabs.map(tab => tab.session_id);
      // nothing says how recently each tab was used before the restart: the focused one first, the rest in the order of the strip
      const order = state.focused ? [state.focused, ...restored.filter(id => id !== state.focused)] : restored;
      set(s => ({
        tabs: [...restored, ...s.tabs.filter(id => !restored.includes(id))],
        recent: [...s.recent, ...order.filter(id => !s.recent.includes(id))],
        loaded: true,
      }));
      return state.focused;
    })();
    const done = run.then(() => undefined);
    reading = done;
    void done.then(() => { if (reading === done) reading = null; });
    return run;
  },
  open: id => set(s => ({
    tabs: s.tabs.includes(id) ? s.tabs : [...s.tabs, id],
    recent: [id, ...s.recent.filter(other => other !== id)],
  })),
  close: id => {
    const { tabs } = get();
    const index = tabs.indexOf(id);
    if (index === -1) return null;
    const next = tabs[index + 1] ?? tabs[index - 1] ?? null;
    set(s => ({ tabs: s.tabs.filter(other => other !== id), recent: s.recent.filter(other => other !== id) }));
    return next;
  },
  remove: id => set(s => ({ tabs: s.tabs.filter(other => other !== id), recent: s.recent.filter(other => other !== id) })),
  // RED stage (M20-T28): the three actions of the pinned tabs do nothing yet
  pin: () => {},
  move: () => {},
  closeMany: () => null,
  save: focused => {
    const waiting = reading;
    const snapshot = () => ({ tabs: get().tabs.map(session_id => ({ session_id })), focused });
    // the state as it is at the action, unless a read was pending: then as it is once that read has been merged in
    const state = waiting ? null : snapshot();
    const api = currentApi();
    saves = saves.then(async () => {
      await waiting;
      await api.tabsSet(state ?? snapshot());
    }).catch(error => { flash(describeError(error)); });
  },
  reset: () => {
    saves = Promise.resolve();
    reading = null;
    set(initial());
  },
}));

resetters.push(() => useTabs.getState().reset());
