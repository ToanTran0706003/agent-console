import { create } from "zustand";
import type { Session } from "../bindings/Session";
import type { SessionState } from "../bindings/SessionState";
import type { SidebarPrefs } from "../bindings/SidebarPrefs";
import { statusVisual } from "../features/sidebar/status";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type SessionsState = {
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

export const useSessions = create<SessionsState>()(set => ({
  byId: {},
  loaded: false,
  load: async api => {
    const list = await api.sessionsList();
    set({ byId: Object.fromEntries(list.map(s => [s.id, s])), loaded: true });
  },
  upsert: s => set(state => ({ byId: { ...state.byId, [s.id]: s } })),
  remove: id =>
    set(state => {
      const { [id]: _gone, ...rest } = state.byId;
      return { byId: rest };
    }),
  prune: projectIds =>
    set(state => ({ byId: Object.fromEntries(Object.entries(state.byId).filter(([, s]) => projectIds.includes(s.project_id))) })),
  reset: () => set({ byId: {}, loaded: false }),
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
  return list.filter(s => ["attention", "fail"].includes(statusVisual(s))).length;
}

/** Lower sorts first. The needs-you states lead, then what is running, then what is quiet, finished last. */
function activityRank(s: Session): number {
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
