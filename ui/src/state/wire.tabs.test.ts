import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { setCurrentApi } from "../ipc/context";
import { useSessions } from "./sessions";
import { useTabs } from "./tabs";
import { useUi } from "./ui";
import { wireStores } from "./wire";

// S-SH-4: keep the existing inactive-tab deletion regression.
test("a_deleted_session_loses_its_tab", async () => {
  const api = new FakeApi();
  setCurrentApi(api);
  useUi.getState().reset();
  useTabs.getState().reset();
  const off = wireStores(api);
  try {
    await useSessions.getState().load(api);
    useUi.getState().openSession("s-a1");
    useUi.getState().openSession("s-run");
    await api.sessionDelete("s-a1", false);
    expect(useTabs.getState().tabs).toEqual(["s-run"]);
    expect(useUi.getState().currentSessionId).toBe("s-run");
  } finally { off(); }
});

// S-SH-4: D10, deletion uses the same neighbour rule as closing a tab.
test("deleting_the_open_session_selects_its_neighbour_tab", async () => {
  const api = new FakeApi();
  setCurrentApi(api);
  await useSessions.getState().load(api);
  useTabs.getState().reset();
  for (const id of ["s-a1", "s-run", "s-wait"]) useUi.getState().openSession(id);
  useUi.getState().openSession("s-run");
  const off = wireStores(api);
  try {
    api.emit("session-removed", { id: "s-run" });
    expect(useUi.getState().currentSessionId).toBe("s-wait");
    expect(useTabs.getState().tabs).toEqual(["s-a1", "s-wait"]);
    api.emit("session-removed", { id: "s-wait" });
    expect(useUi.getState().currentSessionId).toBe("s-a1");
    api.emit("session-removed", { id: "s-a1" });
    expect(useUi.getState().currentSessionId).toBeNull();
  } finally { off(); }
});

// S-SH-4: remove every tab of a deleted project before choosing a survivor.
test("deleting_a_project_selects_a_tab_outside_that_project", async () => {
  const api = new FakeApi();
  setCurrentApi(api);
  await useSessions.getState().load(api);
  useTabs.getState().reset();
  const rows = Object.values(useSessions.getState().byId);
  const a = rows[0]!;
  const b = rows.find(row => row.project_id !== a.project_id)!;
  useSessions.getState().upsert({ ...a, id: "same-project" });
  for (const id of [b.id, a.id, "same-project"]) useUi.getState().openSession(id);
  useUi.getState().openSession(a.id);
  const off = wireStores(api);
  try {
    api.emit("projects-changed", (await api.projectsList()).filter(project => project.id !== a.project_id));
    expect(useTabs.getState().tabs).toEqual([b.id]);
    expect(useUi.getState().currentSessionId).toBe(b.id);
  } finally { off(); }
});
