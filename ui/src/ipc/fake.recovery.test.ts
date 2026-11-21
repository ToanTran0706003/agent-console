import { expect, it } from "vitest";
import { FakeApi } from "./fake";

// S-UB-2
it("fake_lost_list_and_dismiss", async () => {
  const api = new FakeApi();
  const entries = await api.lostList();
  expect(entries).toHaveLength(2);
  expect(new Set(entries.map(e => e.hostId)).size).toBe(2);
  expect(entries.some(e => e.teamLeadId !== null)).toBe(true);
  expect(entries).toEqual([...entries].sort((a, b) => a.hostId.localeCompare(b.hostId) || a.foundAt.localeCompare(b.foundAt)));
  entries[0]!.reason = "app_stopped";
  expect((await api.lostList())[0]!.reason).not.toBe("app_stopped");
  await api.lostDismiss([entries[0]!.sessionId, "missing"]);
  await api.lostDismiss([entries[0]!.sessionId]);
  expect((await api.lostList()).map(e => e.sessionId)).toEqual([entries[1]!.sessionId]);
});
