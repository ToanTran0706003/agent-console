import { create } from "zustand";
import type { TabKind } from "../bindings/TabKind";
import type { TabRef } from "../bindings/TabRef";
import type { TabsState } from "../bindings/TabsState";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import { t } from "../i18n";
import type { Api } from "../ipc/api";
import { currentApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { resetters } from "./registry";
import type { LoadState } from "./settings";

// S-SH-4 (M28-T07): the tabs of the title bar, per workspace: a worktree, a folder project on one host, or a session whose
// worktree row is gone. The core keeps them and says which workspace a session's tab is in (M28-T06). Each action changes this
// copy at once and sends the core that one change; the calls run one after the other. The store never imports `useUi`.

/** A workspace as this window holds it: the core's tabs and active tab, and the order of use, which only this run knows. */
export type Workspace = { key: string; tabs: TabRef[]; active: string | null; recent: string[] };
/**
 * A file or a diff a session's tab shows (M28-T08). A file's target is its path in the session's folder; a diff's is
 * `<group>:<path>`, the Changes group it was opened from (`staged`, `changes` or `untracked`) and the path (`useUi`'s viewer).
 * A terminal tab's (M27-T02) is its number, which the core gives when it makes the tab (`openTerminal`).
 */
export type TabItem = { kind: Exclude<TabKind, "session">; target: string };
/** What a tab is, whatever its id: its kind, its session and its target. */
type Identity = Pick<TabRef, "kind" | "session_id" | "target">;
const sameTab = (a: Identity, b: Identity) => a.kind === b.kind && a.session_id === b.session_id && a.target === b.target;

type TabsData = {
  /** The workspaces that have tabs, in the core's order. */
  workspaces: Workspace[];
  /** The key of the open workspace, whose tabs the strip shows; none on the home screen. */
  current: string | null;
  /** Sessions opened whose tab the core has not returned yet: until it does, their workspace is not known. */
  opening: Set<string>;
  /** The open workspace's tabs of every kind, in the order of the strip. */
  strip: TabRef[];
  /** The open workspace's session tabs, by session id, in the order of the strip. */
  tabs: string[];
  /** Those of them that are pinned. */
  pinned: Set<string>;
  /** Those of them by use, the most recent first (Ctrl Tab); the ones not used in this run follow in strip order. */
  recent: string[];
  loadState: LoadState;
  /** When each tab was last shown (ms), for the palette's ages (M28-T09): this run's opens, and each workspace's last visit for its active tab. */
  seen: Record<string, number>;
  /** The tabs closed in this run, with their workspace, the last one last (Ctrl Shift T, M28-T09). */
  closed: { key: string; tab: TabRef }[];
};

type TabsStore = TabsData & {
  /**
   * Reads what the last run left, before anything is drawn from it, and reopens the workspace that was open. Resolves with the
   * tab to show: that workspace's active tab, else its first one. A tab opened while the read was pending wins. A read
   * writes nothing; one that fails holds queued edits until a successful load.
   */
  load(api: Api): Promise<TabRef | null>;
  /**
   * Opens the session's own tab, or with `item` one of its file or diff tabs (added at the end of its workspace, once), and
   * that workspace. Closes nothing, ends nothing.
   */
  open(id: string, item?: TabItem): void;
  /**
   * M27-T02: a new terminal tab of the session's workspace, "Terminal n" with the lowest free number, its shell (`TabRef.shell`;
   * none: the default one) started when its view first shows. Resolves with the tab for the caller to show, or null when the call
   * failed (said already) or the user opened another tab meanwhile.
   */
  openTerminal(sessionId: string, shell?: string): Promise<TabRef | null>;
  /**
   * Removes tabs of any kind by tab id. When the open workspace's active tab goes, the tab used before it takes over, else its
   * right neighbour, else its left one: resolves with that tab. Null when the active tab stays or no tab is left.
   */
  close(ids: string[]): TabRef | null;
  /** `close` for the sessions' own tabs, by session id. */
  closeMany(ids: string[]): TabRef | null;
  /** Pins the tab (a tab id, or a session id for its own tab) at the end of its workspace's pinned tabs, or unpins it to the start of the others. */
  pin(id: string, on: boolean): void;
  /** Moves the tab (a tab id, or a session id for its own tab) to index `to` of its workspace, kept inside its group (pinned or not). */
  move(id: string, to: number): void;
  /** A session was deleted: its tabs go here at once (the core drops them with it), and nothing is selected for them. */
  remove(id: string): void;
  /**
   * Takes the open workspace's last closed tab off the closed list (with no workspace open, the last closed tab of all) and
   * returns it for the caller to open; its session may be gone since. Opens nothing, wakes nothing.
   */
  reopen(): TabRef | null;
  reset(): void;
};

const initial = (): TabsData => ({
  workspaces: [], current: null, opening: new Set(), strip: [], tabs: [], pinned: new Set(), recent: [], loadState: "loading", seen: {}, closed: [],
});
/** ponytail: the closed list keeps this many; older ones fall off. */
const CLOSED_KEPT = 50;

const same = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((value, i) => value === b[i]);

/** The same tabs in the same order and pins: the strip keeps its reference (a drag in flight is not cancelled by an answer). */
const sameStrip = (a: TabRef[], b: TabRef[]) => a.length === b.length && a.every((tab, i) => tab.id === b[i]!.id && tab.pinned === b[i]!.pinned);

/** The open workspace's tabs for the strip, and its session tabs as `tabs`, `pinned` and `recent`; a list that did not change keeps its reference. */
function view(s: TabsData): TabsData {
  const open = s.workspaces.find(w => w.key === s.current);
  const strip = open?.tabs ?? [];
  const sessionTabs = open?.tabs.filter(tab => tab.kind === "session") ?? [];
  const tabs = sessionTabs.map(tab => tab.session_id);
  const pinned = sessionTabs.filter(tab => tab.pinned).map(tab => tab.session_id);
  const sessionOf = new Map(sessionTabs.map(tab => [tab.id, tab.session_id]));
  const used = (open?.recent ?? []).flatMap(id => sessionOf.get(id) ?? []);
  const recent = [...used, ...tabs.filter(id => !used.includes(id))];
  return {
    ...s,
    strip: sameStrip(strip, s.strip) ? s.strip : strip,
    tabs: same(tabs, s.tabs) ? s.tabs : tabs,
    pinned: same(pinned, [...s.pinned]) ? s.pinned : new Set(pinned),
    recent: same(recent, s.recent) ? s.recent : recent,
  };
}

/** The tab that matches, and its workspace. */
function find(workspaces: Workspace[], match: (tab: TabRef) => boolean): { workspace: Workspace; tab: TabRef } | undefined {
  for (const workspace of workspaces) {
    const tab = workspace.tabs.find(match);
    if (tab) return { workspace, tab };
  }
  return undefined;
}

const identity = (id: string, item?: TabItem): Identity => ({ kind: item?.kind ?? "session", session_id: id, target: item?.target ?? null });
/** A tab by its id, or a session's own tab by the session's id (ids never clash: the core makes tab ids). */
const byId = (id: string) => (tab: TabRef) => tab.id === id || (tab.kind === "session" && tab.session_id === id);

/** A session's own tab in any workspace, for the closing flows (S-SH-7: a pinned tab is not closed). */
export const sessionTab = (id: string): TabRef | undefined => find(useTabs.getState().workspaces, tab => sameTab(tab, identity(id)))?.tab;
/** The workspace that holds a tab of the session, own or file or diff, if any. */
export const workspaceOf = (id: string): Workspace | undefined => find(useTabs.getState().workspaces, tab => tab.session_id === id)?.workspace;
/** A session's file or diff tab in any workspace. */
export const itemTab = (id: string, item: TabItem): TabRef | undefined => find(useTabs.getState().workspaces, tab => sameTab(tab, identity(id, item)))?.tab;
/** A tab of any kind in any workspace, by its id. */
export const tabById = (id: string): TabRef | undefined => find(useTabs.getState().workspaces, tab => tab.id === id)?.tab;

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

function reportedCloseFailures(detail: string, closing: Set<string>): Set<string> | undefined {
  const prefix = "m33.closeFailed ";
  if (!detail.startsWith(prefix)) return;
  try {
    const ids: unknown = JSON.parse(detail.slice(prefix.length));
    if (Array.isArray(ids) && ids.length && ids.every(id => typeof id === "string" && closing.has(id))) {
      return new Set(ids);
    }
  } catch {
    // A rejection without usable ids is reconciled by reading the saved tabs.
  }
}
function restoreFailedClose(state: TabsData, before: TabsData, failed: Set<string>, restoreCurrent: boolean): TabsData {
  let next = state;
  for (const original of before.workspaces) {
    const restored = original.tabs.filter(tab => failed.has(tab.id) && !find(next.workspaces, other => other.id === tab.id));
    if (!restored.length) continue;
    const workspace = next.workspaces.find(w => w.key === original.key);
    const tabs = [...(workspace?.tabs ?? [])];
    for (const tab of restored) {
      const right = original.tabs.slice(original.tabs.indexOf(tab) + 1);
      const at = tabs.findIndex(other => right.some(neighbour => neighbour.id === other.id));
      tabs.splice(at === -1 ? tabs.length : at, 0, tab);
    }
    const active = workspace?.active ?? tabs.find(tab => tab.id === original.active)?.id ?? tabs[0]!.id;
    next = { ...next, ...withTabs(next, original.key, tabs, { active }) };
  }
  const current = restoreCurrent && next.current === null &&
    next.workspaces.some(w => w.key === before.current && w.tabs.some(tab => failed.has(tab.id)))
    ? before.current : next.current;
  return { ...next, current };
}

/** The tab the user opened last: the core's answer for an earlier one leaves the strip where the user is. */
let wanted: Identity | null = null;
/** The calls to the core, one after the other. A failed one is shown, and the window reads the core again. */
let calls: Promise<unknown> = Promise.resolve();
let reading: Promise<TabRef | null> | undefined;
let generation = 0;
type Change = { api: Api; apply(api: Api): Promise<void> };
let pending: Change[] = [];

function enqueue(change: Change): void {
  const scope = generation;
  calls = calls.then(() => {
    if (scope !== generation) return;
    if (useTabs.getState().loadState !== "ready") {
      pending.push(change);
      return;
    }
    return change.apply(change.api);
  }).catch(async error => {
    if (scope !== generation) return;
    flash(describeError(error));
    try {
      const state = await change.api.tabsGet();
      if (scope === generation) useTabs.setState(s => view({ ...s, ...replaced(s, state) }));
    } catch {
      if (scope === generation) useTabs.setState({ loadState: "error" });
    }
  });
}

function send(apply: Change["apply"]): void {
  const api = currentApi();
  const state = useTabs.getState();
  const change = { api, apply };
  if (state.loadState === "ready") enqueue(change);
  else {
    pending.push(change);
    if (state.loadState === "loading" && !reading) void state.load(api);
  }
}

/** The core's answer for one workspace: its tabs as they are now. */
const answer = (workspace: WorkspaceTabs) => useTabs.setState(s => view({ ...s, ...withTabs(s, workspace.key, workspace.tabs) }));

export const useTabs = create<TabsStore>()((set, get) => ({
  ...initial(),
  load: api => {
    if (reading) return reading;
    const scope = generation;
    set({ loadState: "loading" });
    reading = calls.then(() => api.tabsGet()).then(state => {
      if (scope !== generation) return null;
      const open = state.workspaces.find(w => w.key === state.current);
      const focused = open?.tabs.find(t => t.id === open.active) ?? open?.tabs[0] ?? null;
      set(s => {
        const read = replaced(s, state);
        // each workspace's active tab was shown at its last visit
        const seen = { ...s.seen };
        for (const w of state.workspaces) if (w.active !== null && w.last_visit !== null && !(w.active in seen)) seen[w.active] = Date.parse(w.last_visit);
        // the workspace that was open, unless the user already opened a session in this run
        const current = read.current ?? (wanted === null ? state.current : null);
        const workspaces = read.workspaces.map(w => w.key === current && w.key === open?.key && w.active === null && focused
          ? { ...w, active: focused.id } : w);
        return view({ ...s, workspaces, current, loadState: "ready", seen });
      });
      const edits = pending;
      pending = [];
      for (const edit of edits) enqueue(edit);
      return focused;
    }, () => {
      if (scope === generation) set({ loadState: "error" });
      return null;
    }).finally(() => { if (scope === generation) reading = undefined; });
    return reading;
  },
  open: (id, item) => {
    const me = identity(id, item);
    wanted = me;
    const session = me.kind === "session";
    const found = find(get().workspaces, tab => sameTab(tab, me));
    set(s => {
      // a file or diff tab not known yet just waits for the core's answer; its session's tab is already in the strip
      if (!found) return session ? { opening: new Set(s.opening).add(id) } : s;
      const { workspace, tab } = found;
      const opened = { ...workspace, active: tab.id, recent: [tab.id, ...workspace.recent.filter(other => other !== tab.id)] };
      return view({ ...s, workspaces: s.workspaces.map(w => (w === workspace ? opened : w)), current: workspace.key, seen: { ...s.seen, [tab.id]: Date.now() } });
    });
    // a terminal tab is made only by `openTerminal`: an open one is activated
    if (me.kind === "terminal") {
      if (found) send(async api => { const workspace = await api.tabsActivate(found.tab.id); if (workspace) answer(workspace); });
      return;
    }
    send(async api => {
      try {
        const workspace = await api.tabsOpen(me);
        const tab = workspace.tabs.find(t => sameTab(t, me))!;
        // the tab the user still wants: its workspace opens at it, as the core did
        const opens = wanted === me;
        set(s => {
          const known = s.workspaces.find(w => w.key === workspace.key);
          const change = opens || !known ? { active: tab.id, recent: [tab.id, ...(known?.recent ?? []).filter(other => other !== tab.id)] } : {};
          const next = { ...s, ...withTabs(s, workspace.key, workspace.tabs, change) };
          return view({ ...next, current: opens ? workspace.key : next.current, seen: opens ? { ...s.seen, [tab.id]: Date.now() } : s.seen });
        });
      } finally {
        if (session) {
          set(s => {
            const opening = new Set(s.opening);
            return opening.delete(id) ? { opening } : s;
          });
        }
      }
    });
  },
  openTerminal: (sessionId, shell) => {
    const me: Identity = { kind: "terminal", session_id: sessionId, target: null };
    wanted = me;
    return new Promise(resolve => {
      send(async api => {
        let shown: TabRef | null = null;
        try {
          const workspace = await api.tabsOpen({ ...me, ...(shell === undefined ? {} : { shell }) });
          set(s => view({ ...s, ...withTabs(s, workspace.key, workspace.tabs) }));
          // the core made the new tab its workspace's active one
          if (wanted === me) shown = workspace.tabs.find(tab => tab.id === workspace.active) ?? null;
        } finally {
          resolve(shown);
        }
      });
    });
  },
  close: ids => {
    const s = get();
    const gone = new Set(s.workspaces.flatMap(w => w.tabs).filter(tab => ids.includes(tab.id)).map(tab => tab.id));
    if (!gone.size) return null;
    const lost = wanted;
    if (lost !== null && s.workspaces.some(w => w.tabs.some(tab => gone.has(tab.id) && sameTab(tab, lost)))) wanted = null;
    const open = s.workspaces.find(w => w.key === s.current);
    const next = open?.active != null && gone.has(open.active) ? successor(open, gone) : undefined;
    const after = without(s, gone);
    if (next) after.workspaces = after.workspaces.map(w => (w.key === open!.key ? { ...w, active: next.id } : w));
    const requested = s.workspaces.flatMap(w => w.tabs.filter(tab => gone.has(tab.id)).map(tab => ({ key: w.key, tab })));
    const wantedAfterClose = wanted;
    set(view({ ...s, ...after }));
    send(async api => {
      let failed = new Set<string>();
      try {
        await api.tabsClose([...gone]);
      } catch (error) {
        const described = describeError(error);
        const reported = reportedCloseFailures(described.detail, gone);
        if (reported) {
          failed = reported;
          flash(t("m33.closeFailed"), { kind: "error" });
        } else {
          flash(described);
          try {
            const saved = await api.tabsGet();
            failed = new Set(saved.workspaces.flatMap(w => w.tabs.map(tab => tab.id)).filter(id => gone.has(id)));
          } catch {
            failed = gone;
            set({ loadState: "error" });
          }
        }
      }
      const stopped = new Set([...gone].filter(id => !failed.has(id)));
      set(state => {
        const closed = [...state.closed, ...requested.filter(entry => stopped.has(entry.tab.id))].slice(-CLOSED_KEPT);
        // An earlier action's answer can have brought back tabs that were closed optimistically.
        const kept = { ...state, ...without(state, stopped), closed };
        return view(restoreFailedClose(kept, s, failed, wanted === wantedAfterClose));
      });
      if (!failed.size && next) await api.tabsActivate(next.id);
    });
    return next ?? null;
  },
  closeMany: ids => {
    const closing = new Set(ids);
    return get().close(get().workspaces.flatMap(w => w.tabs).filter(tab => tab.kind === "session" && closing.has(tab.session_id)).map(tab => tab.id));
  },
  pin: (id, on) => {
    const found = find(get().workspaces, byId(id));
    if (!found || found.tab.pinned === on) return;
    const { workspace, tab } = found;
    const others = workspace.tabs.filter(other => other !== tab);
    const tabs = [...others.filter(other => other.pinned), { ...tab, pinned: on }, ...others.filter(other => !other.pinned)];
    set(s => view({ ...s, ...withTabs(s, workspace.key, tabs) }));
    send(async api => answer(await api.tabsPin(tab.id, on)));
  },
  move: (id, to) => {
    const found = find(get().workspaces, byId(id));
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
  reopen: () => {
    const { closed, current } = get();
    const at = current === null ? closed.length - 1 : closed.map(entry => entry.key).lastIndexOf(current);
    if (at < 0) return null;
    set({ closed: closed.filter((_, i) => i !== at) });
    return closed[at]!.tab;
  },
  reset: () => {
    generation += 1;
    pending = [];
    reading = undefined;
    calls = Promise.resolve();
    wanted = null;
    set(initial());
  },
}));

resetters.push(() => useTabs.getState().reset());
