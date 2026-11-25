import { create } from "zustand";
import type { SpawnRequest } from "../bindings/SpawnRequest";
import type { TeamView } from "../bindings/TeamView";
import type { Api } from "../ipc/api";
import { describeError } from "../ipc/errorText";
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
  /** Forget every lead that `alive` refuses, with its view and its spawn requests (a deleted lead, or one pruned with its project). */
  forget(alive: (leadId: string) => boolean): void;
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
  forget: alive => set(s => Object.keys(s.byLead).every(alive) && s.pending.every(r => alive(r.lead_id)) ? s : {
    byLead: Object.fromEntries(Object.entries(s.byLead).filter(([id]) => alive(id))),
    pending: s.pending.filter(r => alive(r.lead_id)),
  }),
  reset: () => set({ byLead: {}, pending: [] }),
}));

resetters.push(() => useTeam.getState().reset());

/**
 * `team-changed` keeps the store, a deleted lead leaves it, and the requests that were waiting before the app started are
 * read once the session list is known. Only when some session leads a team: a user without one makes no team call (U7).
 * Once the list is known, a lead that is not in it (its project was pruned, which sends no `session-removed`) leaves too.
 */
export function subscribeTeam(api: Api): () => void {
  const hydrate = () => {
    if (Object.values(useSessions.getState().byId).some(s => s.team?.role === "lead")) {
      void useTeam.getState().hydrate(api).catch(e => flash(describeError(e)));
    }
  };
  const offs = [
    api.on("team-changed", view => useTeam.getState().set(view)),
    api.on("session-removed", ({ id }) => useTeam.getState().forget(lead => lead !== id)),
    useSessions.subscribe((state, before) => {
      if (!state.loaded) return;
      if (!before.loaded) hydrate();
      if (state.byId !== before.byId) useTeam.getState().forget(lead => lead in state.byId);
    }),
  ];
  if (useSessions.getState().loaded) hydrate();
  return () => { for (const off of offs) off(); };
}
