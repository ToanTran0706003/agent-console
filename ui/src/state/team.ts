import { create } from "zustand";
import type { SpawnRequest } from "../bindings/SpawnRequest";
import type { TeamView } from "../bindings/TeamView";
import type { Api } from "../ipc/api";
import { errorText } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { resetters } from "./registry";
import { useSessions } from "./sessions";

type TeamState = {
  /** The newest view of each lead's team: read once when its meeting opens, then kept by `team-changed`. */
  byLead: Record<string, TeamView>;
  /** Every spawn request still waiting for an answer, oldest first. */
  pending: SpawnRequest[];
  /** Keep `view` as its lead's team: its spawn requests replace that lead's, the new ones queue at the end. */
  set(view: TeamView): void;
  /** Read the spawn requests that outlived the window (events only fire on change), for the leads no view has been seen of. */
  hydrate(api: Api): Promise<void>;
  /** The spawn requests the user has to answer, over all teams. */
  requests(): SpawnRequest[];
  /** Forget a lead (it was deleted). */
  drop(leadId: string): void;
  reset(): void;
};

export const useTeam = create<TeamState>()((set, get) => ({
  byLead: {},
  pending: [],
  set: view => set(s => {
    const kept = s.pending.filter(r => r.lead_id !== view.lead_id || view.spawn_requests.some(n => n.request_id === r.request_id));
    const added = view.spawn_requests.filter(n => !s.pending.some(r => r.request_id === n.request_id));
    return { byLead: { ...s.byLead, [view.lead_id]: view }, pending: [...kept, ...added] };
  }),
  hydrate: async api => {
    const read = await api.teamRequests();
    // a lead whose view arrived meanwhile is newer than this read
    set(s => ({ pending: [...read.filter(r => !(r.lead_id in s.byLead)), ...s.pending.filter(r => r.lead_id in s.byLead)] }));
  },
  requests: () => get().pending,
  drop: leadId => set(s => ({
    byLead: Object.fromEntries(Object.entries(s.byLead).filter(([id]) => id !== leadId)),
    pending: s.pending.filter(r => r.lead_id !== leadId),
  })),
  reset: () => set({ byLead: {}, pending: [] }),
}));

resetters.push(() => useTeam.getState().reset());

/**
 * `team-changed` keeps the store, a deleted lead leaves it, and the requests that were waiting before the app started are
 * read once the session list is known. Only when some session leads a team: a user without one makes no team call (U7).
 */
export function subscribeTeam(api: Api): () => void {
  const hydrate = () => {
    if (Object.values(useSessions.getState().byId).some(s => s.team?.role === "lead")) {
      void useTeam.getState().hydrate(api).catch(e => flash(errorText(e)));
    }
  };
  const offs = [
    api.on("team-changed", view => useTeam.getState().set(view)),
    api.on("session-removed", ({ id }) => useTeam.getState().drop(id)),
    useSessions.subscribe((state, before) => { if (state.loaded && !before.loaded) hydrate(); }),
  ];
  if (useSessions.getState().loaded) hydrate();
  return () => { for (const off of offs) off(); };
}
