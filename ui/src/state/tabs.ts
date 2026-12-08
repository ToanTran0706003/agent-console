import { create } from "zustand";
import type { TabRef } from "../bindings/TabRef";
import type { TabsState } from "../bindings/TabsState";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import type { Api } from "../ipc/api";
import { currentApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { resetters } from "./registry";

// S-SH-4 (M28-T07): the tabs of the title bar, per workspace: a worktree, a folder project on one host, or a session whose
// worktree row is gone. The core keeps them and says which workspace a session's tab is in (M28-T06). Each action changes this
// copy at once and sends the core that one change; the calls run one after the other. The store never imports `useUi`.

/** A workspace as this window holds it: the core's tabs and active tab, and the order of use, which only this run knows. */
export type Workspace = { key: string; tabs: TabRef[]; active: string | null; recent: string[] };

type TabsData = {
  /** The workspaces that have tabs, in the core's order. */
  workspaces: Workspace[];
  /** The key of the open workspace, whose tabs the strip shows; none on the home screen. */
  current: string | null;
  /** Sessions opened whose tab the core has not returned yet: until it does, their workspace is not known. */
  opening: Set<string>;
  /** The open workspace's session tabs, by session id, in the order of the strip. */
  tabs: string[];
  /** Those of them that are pinned. */
  pinned: Set<string>;
  /** Those of them by use, the most recent first (Ctrl Tab); the ones not used in this run follow in strip order. */
  recent: string[];
  /** The core's copy has been read (or could not be). */
  loaded: boolean;
};

type TabsStore = TabsData & {
  /**
   * Reads what the last run left, before anything is drawn from it, and reopens the workspace that was open. Resolves with the
   * session to show: that workspace's active tab, else its first one. A session opened while the read was pending wins. A read
   * writes nothing; one that fails shows the error once and leaves no tab.
   */
  load(api: Api): Promise<string | null>;
  /** Opens the session's tab (added at the end of its workspace, once) and its workspace. Closes nothing, ends nothing. */
  open(id: string): void;
  /**
   * Removes the sessions' tabs. When the open workspace's active tab goes, the tab used before it takes over, else its right
   * neighbour, else its left one: resolves with that tab's session. Null when the active tab stays or no tab is left.
   */
  closeMany(ids: string[]): string | null;
  /** Pins the tab at the end of its workspace's pinned tabs, or unpins it to the start of the others. */
  pin(id: string, on: boolean): void;
  /** Moves the tab to index `to` of its workspace, kept inside its group (pinned or not). */
  move(id: string, to: number): void;
  /** A session was deleted: its tabs go here at once (the core drops them with it), and nothing is selected for them. */
  remove(id: string): void;
  reset(): void;
};

const initial = (): TabsData => ({
  workspaces: [], current: null, opening: new Set(), tabs: [], pinned: new Set(), recent: [], loaded: false,
});

const same = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((value, i) => value === b[i]);

/** The open workspace's session tabs for the strip, as `tabs`, `pinned` and `recent`; a list that did not change keeps its reference. */
function view(s: TabsData): TabsData {
  const open = s.workspaces.find(w => w.key === s.current);
  const sessionTabs = open?.tabs.filter(tab => tab.kind === "session") ?? [];
  const tabs = sessionTabs.map(tab => tab.session_id);
  const pinned = sessionTabs.filter(tab => tab.pinned).map(tab => tab.session_id);
  const sessionOf = new Map(sessionTabs.map(tab => [tab.id, tab.session_id]));
  const used = (open?.recent ?? []).flatMap(id => sessionOf.get(id) ?? []);
  const recent = [...used, ...tabs.filter(id => !used.includes(id))];
  return {
    ...s,
    tabs: same(tabs, s.tabs) ? s.tabs : tabs,
    pinned: same(pinned, [...s.pinned]) ? s.pinned : new Set(pinned),
    recent: same(recent, s.recent) ? s.recent : recent,
  };
}

/** A session's own tab, and its workspace. */
function find(workspaces: Workspace[], id: string): { workspace: Workspace; tab: TabRef } | undefined {
  for (const workspace of workspaces) {
    const tab = workspace.tabs.find(t => t.kind === "session" && t.session_id === id);
    if (tab) return { workspace, tab };
  }
  return undefined;
}

/** A session's own tab in any workspace, for the closing flows (S-SH-7: a pinned tab is not closed). */
export const sessionTab = (id: string): TabRef | undefined => find(useTabs.getState().workspaces, id)?.tab;

/** The tab ids of workspace `key` replaced by `tabs`; an emptied workspace goes, and an emptied open one is no longer open. */
function withTabs(s: TabsData, key: string, tabs: TabRef[], change: Partial<Workspace> = {}): Pick<TabsData, "workspaces" | "current"> {
  const ids = new Set(tabs.map(tab => tab.id));
  const old = s.workspaces.find(w => w.key === key);
  const workspace: Workspace = {
    key,
    tabs,
    active: old?.active != null && ids.has(old.active) ? old.active : null,
    recent: (old?.recent ?? []).filter(id => ids.has(id)),
    ...change,
  };
  // a tab whose session changed workspace (its worktree row went) leaves the one it was in
  const others = s.workspaces.flatMap(w => {
    if (w.key === key) return [];
    const kept = w.tabs.filter(tab => !ids.has(tab.id));
    return kept.length === w.tabs.length ? [w] : kept.length ? [{ ...w, tabs: kept }] : [];
  });
  const at = s.workspaces.findIndex(w => w.key === key);
  const workspaces = tabs.length ? (at === -1 ? [...others, workspace] : [...others.slice(0, at), workspace, ...others.slice(at)]) : others;
  return { workspaces, current: workspaces.some(w => w.key === s.current) ? s.current : null };
}

/** The tabs removed from every workspace (`active` and `recent` follow); emptied workspaces go. */
function without(s: TabsData, gone: Set<string>): Pick<TabsData, "workspaces" | "current"> {
  const workspaces = s.workspaces.flatMap(w => {
    const tabs = w.tabs.filter(tab => !gone.has(tab.id));
    if (tabs.length === w.tabs.length) return [w];
    if (!tabs.length) return [];
    return [{ ...w, tabs, active: w.active !== null && gone.has(w.active) ? null : w.active, recent: w.recent.filter(id => !gone.has(id)) }];
  });
  return { workspaces, current: workspaces.some(w => w.key === s.current) ? s.current : null };
}

/** What takes over from a closing active tab: the tab used before it, else its right neighbour, else its left one. */
function successor(workspace: Workspace, gone: Set<string>): TabRef | undefined {
  const kept = (tab: TabRef) => !gone.has(tab.id);
  const used = workspace.recent.find(id => !gone.has(id));
  const index = workspace.tabs.findIndex(tab => tab.id === workspace.active);
  return workspace.tabs.find(tab => tab.id === used)
    ?? workspace.tabs.slice(index + 1).find(kept) ?? workspace.tabs.slice(0, index).reverse().find(kept);
}

/** The whole state the core returned, keeping what only this run knows (the order of use, and the active tabs it chose). */
function replaced(s: TabsData, state: TabsState): Pick<TabsData, "workspaces" | "current"> {
  const workspaces = state.workspaces.map(w => {
    const old = s.workspaces.find(o => o.key === w.key);
    const ids = new Set(w.tabs.map(tab => tab.id));
    return {
      key: w.key,
      tabs: w.tabs,
      active: old?.active != null && ids.has(old.active) ? old.active : w.active,
      // nothing says how recently each tab was used before the restart: only the active one counts as used
      recent: (old?.recent ?? (w.active === null ? [] : [w.active])).filter(id => ids.has(id)),
    };
  });
  return { workspaces, current: workspaces.some(w => w.key === s.current) ? s.current : null };
}

/** The session the user opened last: the core's answer for an earlier one leaves the strip where the user is. */
let wanted: string | null = null;
/** The calls to the core, one after the other. A failed one is shown, and the window reads the core again. */
let calls: Promise<unknown> = Promise.resolve();

function send(step: (api: Api) => Promise<void>): void {
  const api = currentApi();
  calls = calls.then(() => step(api)).catch(async error => {
    flash(describeError(error));
    try {
      const state = await api.tabsGet();
      useTabs.setState(s => view({ ...s, ...replaced(s, state) }));
    } catch {
      // the error is shown already; the next answer brings its workspace back
    }
  });
}

/** The core's answer for one workspace: its tabs as they are now. */
const answer = (workspace: WorkspaceTabs) => useTabs.setState(s => view({ ...s, ...withTabs(s, workspace.key, workspace.tabs) }));

export const useTabs = create<TabsStore>()((set, get) => ({
  ...initial(),
  load: api => {
    const read = calls.then(() => api.tabsGet());
    calls = read.catch(() => undefined);
    return read.then(state => {
      set(s => {
        const read = replaced(s, state);
        // the workspace that was open, unless the user already opened a session in this run
        return view({ ...s, ...read, current: read.current ?? (wanted === null ? state.current : null), loaded: true });
      });
      const open = state.workspaces.find(w => w.key === state.current);
      const tab = open?.tabs.find(t => t.id === open.active) ?? open?.tabs[0];
      return tab?.session_id ?? null;
    }, error => {
      set({ loaded: true });
      flash(describeError(error));
      return null;
    });
  },
  open: id => {
    wanted = id;
    const found = find(get().workspaces, id);
    set(s => {
      if (!found) return { opening: new Set(s.opening).add(id) };
      const { workspace, tab } = found;
      const opened = { ...workspace, active: tab.id, recent: [tab.id, ...workspace.recent.filter(other => other !== tab.id)] };
      return view({ ...s, workspaces: s.workspaces.map(w => (w === workspace ? opened : w)), current: workspace.key });
    });
    send(async api => {
      try {
        const workspace = await api.tabsOpen({ session_id: id, kind: "session", target: null });
        const tab = workspace.tabs.find(t => t.kind === "session" && t.session_id === id)!;
        // the session the user still wants: its workspace opens at its tab, as the core did
        const opens = wanted === id;
        set(s => {
          const known = s.workspaces.find(w => w.key === workspace.key);
          const change = opens || !known ? { active: tab.id, recent: [tab.id, ...(known?.recent ?? []).filter(other => other !== tab.id)] } : {};
          const next = { ...s, ...withTabs(s, workspace.key, workspace.tabs, change) };
          return view({ ...next, current: opens ? workspace.key : next.current });
        });
      } finally {
        set(s => {
          const opening = new Set(s.opening);
          return opening.delete(id) ? { opening } : s;
        });
      }
    });
  },
  closeMany: ids => {
    const s = get();
    const closing = new Set(ids);
    const gone = new Set(s.workspaces.flatMap(w => w.tabs).filter(tab => tab.kind === "session" && closing.has(tab.session_id)).map(tab => tab.id));
    if (!gone.size) return null;
    if (wanted !== null && closing.has(wanted)) wanted = null;
    const open = s.workspaces.find(w => w.key === s.current);
    const next = open?.active != null && gone.has(open.active) ? successor(open, gone) : undefined;
    const after = without(s, gone);
    if (next) after.workspaces = after.workspaces.map(w => (w.key === open!.key ? { ...w, active: next.id } : w));
    set(view({ ...s, ...after }));
    const back = (t: TabsData) => t.workspaces.some(w => w.tabs.some(tab => gone.has(tab.id)));
    send(async api => {
      await api.tabsClose([...gone]);
      // an answer that came between this close and its call brought the closed tabs back: they go again
      set(t => (back(t) ? view({ ...t, ...without(t, gone) }) : t));
      if (next) await api.tabsActivate(next.id);
    });
    return next?.session_id ?? null;
  },
  pin: (id, on) => {
    const found = find(get().workspaces, id);
    if (!found || found.tab.pinned === on) return;
    const { workspace, tab } = found;
    const others = workspace.tabs.filter(other => other !== tab);
    const tabs = [...others.filter(other => other.pinned), { ...tab, pinned: on }, ...others.filter(other => !other.pinned)];
    set(s => view({ ...s, ...withTabs(s, workspace.key, tabs) }));
    send(async api => answer(await api.tabsPin(tab.id, on)));
  },
  move: (id, to) => {
    const found = find(get().workspaces, id);
    if (!found || !Number.isInteger(to)) return;
    const { workspace, tab } = found;
    const index = workspace.tabs.indexOf(tab);
    const pinnedCount = workspace.tabs.filter(other => other.pinned).length;
    const [start, end] = tab.pinned ? [0, pinnedCount - 1] : [pinnedCount, workspace.tabs.length - 1];
    const target = Math.max(start, Math.min(end, to));
    if (target === index) return;
    const tabs = workspace.tabs.filter(other => other !== tab);
    tabs.splice(target, 0, tab);
    set(s => view({ ...s, ...withTabs(s, workspace.key, tabs) }));
    send(async api => answer(await api.tabsMove(tab.id, target)));
  },
  remove: id => set(s => {
    const gone = new Set(s.workspaces.flatMap(w => w.tabs).filter(tab => tab.session_id === id).map(tab => tab.id));
    return gone.size ? view({ ...s, ...without(s, gone) }) : s;
  }),
  reset: () => {
    calls = Promise.resolve();
    wanted = null;
    set(initial());
  },
}));

resetters.push(() => useTabs.getState().reset());
