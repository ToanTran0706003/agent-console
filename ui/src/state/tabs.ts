import { create } from "zustand";
import type { TabsState } from "../bindings/TabsState";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import type { Api } from "../ipc/api";
import { currentApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { resetters } from "./registry";

// S-SH-4 (M20-T27): the open tabs of the title bar. The core keeps them per workspace (M28-T06: `tabs_get`, `tabs_open`, …);
// this is the copy the window draws from. A tab is a session id. The store never imports `useUi`: the caller says which tab
// has the focus when it saves.

type TabsData = {
  /** The open tabs, in the order of the strip. */
  tabs: string[];
  /** The pinned prefix of the strip, restored and saved with the tabs. */
  pinned: Set<string>;
  /** The same ids, the most recently used first (Ctrl Tab). Not saved. */
  recent: string[];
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
  /** Removes tabs together. Put the selected tab first to choose its next neighbour. */
  closeMany(ids: string[]): string | null;
  pin(id: string, on: boolean): void;
  move(id: string, to: number): void;
  /** A session was deleted: its tab goes, and nothing is selected for it. */
  remove(id: string): void;
  /** Queues a save of the state with `focused` as the tab that has the focus: the core gets what changed. Fire and forget, one after the other. */
  save(focused: string | null): void;
  reset(): void;
};

const initial = (): TabsData => ({ tabs: [], pinned: new Set(), recent: [], loaded: false });

/**
 * The session tabs of every workspace, flattened into today's single strip: the workspaces in the core's order, and the
 * focus as the open workspace's active tab. Until the strip shows one workspace (M28-T07), file and diff tabs are left out.
 */
export function flatten(state: TabsState): { tabs: { session_id: string; pinned: boolean }[]; focused: string | null } {
  const tabs = state.workspaces.flatMap(w => w.tabs.filter(tab => tab.kind === "session").map(({ session_id, pinned }) => ({ session_id, pinned })));
  const current = state.workspaces.find(w => w.key === state.current);
  const active = current?.tabs.find(tab => tab.id === current.active);
  return { tabs, focused: active?.kind === "session" ? active.session_id : null };
}

/** What the core holds, from its last answers: each session tab (by session id), each workspace's session tabs in order, the focus. */
let core = { tabs: new Map<string, { id: string; key: string; pinned: boolean }>(), order: new Map<string, string[]>(), focused: null as string | null };

function remember(workspace: WorkspaceTabs): void {
  const sessions = workspace.tabs.filter(tab => tab.kind === "session");
  for (const tab of sessions) core.tabs.set(tab.session_id, { id: tab.id, key: workspace.key, pinned: tab.pinned });
  core.order.set(workspace.key, sessions.map(tab => tab.session_id));
}

/**
 * Sends the core what changed since its last answer, one tab at a time (M28-T06 has no whole-state write): closed tabs, new
 * ones, pins, the order inside each workspace, then the focus. A failed call leaves `core` as the core is, so the next save
 * sends what is still missing.
 */
async function sync(api: Api, tabs: string[], pinned: Set<string>, focused: string | null): Promise<void> {
  const gone = [...core.tabs.keys()].filter(id => !tabs.includes(id));
  if (gone.length) {
    await api.tabsClose(gone.map(id => core.tabs.get(id)!.id));
    for (const id of gone) {
      const { key } = core.tabs.get(id)!;
      core.tabs.delete(id);
      core.order.set(key, core.order.get(key)!.filter(other => other !== id));
    }
    if (core.focused !== null && gone.includes(core.focused)) core.focused = null;
  }
  for (const id of tabs) {
    if (!core.tabs.has(id)) {
      remember(await api.tabsOpen({ session_id: id, kind: "session", target: null }));
      core.focused = id;
    }
    const tab = core.tabs.get(id)!;
    if (tab.pinned !== pinned.has(id)) remember(await api.tabsPin(tab.id, pinned.has(id)));
  }
  for (const key of core.order.keys()) {
    const want = tabs.filter(id => core.tabs.get(id)?.key === key);
    for (const [index, id] of want.entries()) {
      if (core.order.get(key)![index] !== id) remember(await api.tabsMove(core.tabs.get(id)!.id, index));
    }
  }
  // a focus that is not a tab counts as none, as the core's old whole-state write had it
  const tab = focused === null ? undefined : core.tabs.get(focused);
  if ((tab ? focused : null) !== core.focused) {
    await api.tabsActivate(tab?.id ?? null);
    core.focused = tab ? focused : null;
  }
}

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
      core = { tabs: new Map(), order: new Map(), focused: null };
      state.workspaces.forEach(remember);
      const saved = flatten(state);
      core.focused = saved.focused;
      const restored = saved.tabs.map(tab => tab.session_id);
      // nothing says how recently each tab was used before the restart: the focused one first, the rest in the order of the strip
      const order = saved.focused ? [saved.focused, ...restored.filter(id => id !== saved.focused)] : restored;
      set(s => {
        const pinned = new Set([...saved.tabs.filter(tab => tab.pinned).map(tab => tab.session_id), ...s.pinned]);
        const merged = [...restored, ...s.tabs.filter(id => !restored.includes(id))];
        return {
          tabs: [...merged.filter(id => pinned.has(id)), ...merged.filter(id => !pinned.has(id))],
          pinned,
          recent: [...s.recent, ...order.filter(id => !s.recent.includes(id))],
          loaded: true,
        };
      });
      return saved.focused;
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
  close: id => get().closeMany([id]),
  closeMany: ids => {
    const { tabs, pinned, recent } = get();
    const closing = new Set(ids.filter(id => tabs.includes(id)));
    const first = closing.values().next().value;
    if (first === undefined) return null;
    const keep = (id: string) => !closing.has(id);
    const index = tabs.indexOf(first);
    const next = tabs.slice(index + 1).find(keep) ?? tabs.slice(0, index).reverse().find(keep) ?? null;
    const keptPins = [...pinned].filter(keep);
    set({ tabs: tabs.filter(keep), recent: recent.filter(keep), pinned: keptPins.length === pinned.size ? pinned : new Set(keptPins) });
    return next;
  },
  pin: (id, on) => {
    const { tabs, pinned } = get();
    if (!tabs.includes(id) || pinned.has(id) === on) return;
    const nextPinned = new Set(pinned);
    const nextTabs = tabs.filter(other => other !== id);
    if (on) nextPinned.add(id);
    else nextPinned.delete(id);
    nextTabs.splice(on ? nextPinned.size - 1 : nextPinned.size, 0, id);
    set({ tabs: nextTabs, pinned: nextPinned });
  },
  move: (id, to) => {
    const { tabs, pinned } = get();
    const index = tabs.indexOf(id);
    if (index === -1 || !Number.isInteger(to)) return;
    const start = pinned.has(id) ? 0 : pinned.size;
    const end = pinned.has(id) ? pinned.size - 1 : tabs.length - 1;
    const target = Math.max(start, Math.min(end, to));
    if (target === index) return;
    const next = [...tabs];
    next.splice(index, 1);
    next.splice(target, 0, id);
    set({ tabs: next });
  },
  remove: id => set(s => {
    const pinned = s.pinned.has(id) ? new Set([...s.pinned].filter(other => other !== id)) : s.pinned;
    return { tabs: s.tabs.filter(other => other !== id), recent: s.recent.filter(other => other !== id), pinned };
  }),
  save: focused => {
    const waiting = reading;
    // the state as it is at the action, unless a read was pending: then as it is once that read has been merged in
    const state = waiting ? null : get();
    const api = currentApi();
    saves = saves.then(async () => {
      await waiting;
      const { tabs, pinned } = state ?? get();
      await sync(api, tabs, pinned, focused);
    }).catch(error => { flash(describeError(error)); });
  },
  reset: () => {
    saves = Promise.resolve();
    reading = null;
    core = { tabs: new Map(), order: new Map(), focused: null };
    set(initial());
  },
}));

resetters.push(() => useTabs.getState().reset());
