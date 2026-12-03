import { create } from "zustand";
import type { Session } from "../bindings/Session";
import type { SessionState } from "../bindings/SessionState";
import type { SidebarPrefs } from "../bindings/SidebarPrefs";
import { needsYou, statusVisual } from "../features/sidebar/status";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type SessionsState = {
  loading: boolean;
  error: { cause: unknown } | null;
  byId: Record<string, Session>;
  loaded: boolean;
  load(api: Api): Promise<void>;
  /** Add or replace one session: `session-changed` and the result of a command both end here. */
  upsert(s: Session): void;
  remove(id: string): void;
  /** Drop the sessions of projects that are gone (the core drops them with the project, without a `session-removed`). */
  prune(projectIds: string[]): void;
  reset(): void;
};

// The most recent load alone can publish its snapshot. Replay changes received while it was pending.
// Each change sees the snapshot as loaded (`base`) and the map being built from it.
let pendingChanges: ((sessions: Map<string, Session>, base: ReadonlyMap<string, Session>) => void)[] | null = null;

function isNewerTimestamp(a: string, b: string): boolean {
  const aTime = Date.parse(a);
  const bTime = Date.parse(b);
  if (aTime !== bTime) return aTime > bTime;
  // RFC 3339 timestamps from the core can include sub-millisecond precision.
  return Number(a.match(/\.\d+/)?.[0] ?? 0) > Number(b.match(/\.\d+/)?.[0] ?? 0);
}

// Sessions come from IPC as plain JSON (Option fields are null), so this is enough.
function sameJson(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a);
  return ka.length === Object.keys(b).length && ka.every(k => k in b && sameJson((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

export const sessionsListReady = (s: SessionsState) => s.loaded && !s.loading && s.error === null;

export const useSessions = create<SessionsState>()(set => ({
  byId: {},
  loaded: false,
  loading: false,
  error: null,
  load: async api => {
    const changes: NonNullable<typeof pendingChanges> = [];
    pendingChanges = changes;
    // S-RS-1: a list on screen stays there while it is read again (a resync) and when that read fails. The sidebar, the
    // needs list and Split view hide it only while it loads for the first time or after a load that failed.
    const shown = (s: SessionsState) => s.loaded && s.error === null;
    set(s => (shown(s) ? s : { loading: true }));
    try {
      const list = await api.sessionsList();
      if (pendingChanges !== changes) return;
      const sessions = new Map(list.map(s => [s.id, s]));
      const base = new Map(sessions);
      for (const change of changes) change(sessions, base);
      pendingChanges = null;
      set({ byId: Object.fromEntries(sessions), loaded: true, error: null, loading: false });
    } catch (error) {
      if (pendingChanges === changes) {
        pendingChanges = null;
        set(s => (shown(s) ? s : { error: { cause: error }, loading: false }));
      }
      throw error;
    }
  },
  upsert: s => {
    // S-RS-11: an event that changes nothing wakes nobody and leaves no replay entry; the store already holds that record.
    if (sameJson(useSessions.getState().byId[s.id], s)) return;
    pendingChanges?.push((sessions, base) => {
      const saved = base.get(s.id);
      // Compare with the snapshot's own record: on a tie it wins (it already holds this event). Events newer
      // than it replay in arrival order, so the later of two same-second events wins. Removals always apply.
      if (!saved || isNewerTimestamp(s.updated_at, saved.updated_at)) sessions.set(s.id, s);
    });
    set(state => ({ byId: { ...state.byId, [s.id]: s } }));
  },
  remove: id => {
    pendingChanges?.push(sessions => sessions.delete(id));
    set(state => {
      const { [id]: _gone, ...rest } = state.byId;
      return { byId: rest };
    });
  },
  prune: projectIds => {
    const keep = (s: Session) => projectIds.includes(s.project_id);
    pendingChanges?.push(sessions => {
      for (const [id, session] of sessions) if (!keep(session)) sessions.delete(id);
    });
    set(state => ({ byId: Object.fromEntries(Object.entries(state.byId).filter(([, s]) => keep(s))) }));
  },
  reset: () => {
    pendingChanges = null;
    set({ byId: {}, loaded: false, loading: false, error: null });
  },
}));

resetters.push(() => useSessions.getState().reset());

/** Keep the store in step with the core: `session-changed` adds or replaces a session, `session-removed` drops it. */
export function subscribeSessions(api: Api): () => void {
  const offs = [api.on("session-changed", s => useSessions.getState().upsert(s)), api.on("session-removed", ({ id }) => useSessions.getState().remove(id))];
  return () => {
    for (const off of offs) off();
  };
}

/** How many sessions wait for the user: a permission to answer, a turn to read, or a failure (the badge on Split view). */
export function needsYouCount(list: Session[]): number {
  return list.filter(needsYou).length;
}

/** Lower sorts first. The needs-you states lead, then what is running, then what is quiet, finished last. */
export function activityRank(s: Session): number {
  const visual = statusVisual(s);
  if (visual === "attention") return 0;
  if (visual === "fail") return 1;
  const byState: Partial<Record<SessionState, number>> = { working: 2, waiting_input: 3, starting: 4, sleeping: 5, exited: 6, done: 7 };
  return byState[s.state] ?? 8;
}

/** The sessions the sidebar lists: finished ones only with `show_done`, only the picked host, pinned first, then `sort_by`. */
export function visibleSessions(list: Session[], prefs: SidebarPrefs, hostFilter: string | null): Session[] {
  const shown = list.filter(s => (prefs.show_done || s.state !== "done") && (hostFilter === null || s.host_id === hostFilter));
  const within = {
    activity: (a: Session, b: Session) => activityRank(a) - activityRank(b) || b.updated_at.localeCompare(a.updated_at),
    recent: (a: Session, b: Session) => b.created_at.localeCompare(a.created_at),
    name: (a: Session, b: Session) => a.title.localeCompare(b.title, "vi"),
  }[prefs.sort_by];
  return shown.sort((a, b) => Number(b.pinned) - Number(a.pinned) || within(a, b));
}
