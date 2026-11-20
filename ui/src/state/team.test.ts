import { beforeEach, expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { mkSpawn, mkView } from "../test/factories";
import { resetters } from "./registry";
import { useSessions } from "./sessions";
import { subscribeTeam, useTeam } from "./team";

beforeEach(() => { for (const reset of resetters) reset(); });

// S-TEAM-13: `projects-changed` prunes the sessions of a removed project without a `session-removed`, so a lead can vanish
// from the session list silently. Its view and its spawn requests must go with it, or the queue would ask about a ghost.
test("a lead pruned from the session list takes its view and its spawn requests with it", async () => {
  const api = new FakeApi();
  await useSessions.getState().load(api);
  const off = subscribeTeam(api);
  const keep = api.sessions[0]!;
  const gone = api.sessions.find(s => s.project_id !== keep.project_id)!;
  for (const lead of [keep, gone]) api.emit("team-changed", mkView({ lead_id: lead.id, spawn_requests: [mkSpawn({ request_id: `r-${lead.id}`, lead_id: lead.id })] }));
  expect(useTeam.getState().requests().map(r => r.lead_id)).toEqual([keep.id, gone.id]);
  useSessions.getState().prune([keep.project_id]);
  expect(useSessions.getState().byId[gone.id]).toBeUndefined();
  expect(useTeam.getState().requests().map(r => r.lead_id)).toEqual([keep.id]);
  expect(Object.keys(useTeam.getState().byLead)).toEqual([keep.id]);
  off();
});

// The events are subscribed before the session list is read: what arrives first is kept until the list says who exists.
test("nothing is dropped before the session list is loaded; afterwards only the leads it does not know", async () => {
  const api = new FakeApi();
  const off = subscribeTeam(api);
  const known = api.sessions[0]!.id;
  for (const lead of [known, "ghost"]) api.emit("team-changed", mkView({ lead_id: lead, spawn_requests: [mkSpawn({ request_id: `r-${lead}`, lead_id: lead })] }));
  expect(useTeam.getState().requests()).toHaveLength(2);
  await useSessions.getState().load(api);
  expect(useTeam.getState().requests().map(r => r.lead_id)).toEqual([known]);
  expect(Object.keys(useTeam.getState().byLead)).toEqual([known]);
  off();
});
