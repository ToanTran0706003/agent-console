import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { setCurrentApi } from "../ipc/context";
import { shareWorkspace } from "../test/factories";
import { useSessions } from "./sessions";
import { useTabs } from "./tabs";
import { useUi } from "./ui";
import { wireStores } from "./wire";

/** The calls run one after the other: let them all run. */
const settle = () => new Promise<void>(resolve => setTimeout(resolve, 0));
/** Opens the sessions as clicks do: each one answered by the core before the next. */
async function open(...ids: string[]) {
  for (const id of ids) {
    useUi.getState().openSession(id);
    await settle();
  }
}
async function setup(api: FakeApi) {
  setCurrentApi(api);
  useUi.getState().reset();
  useTabs.getState().reset();
  await useSessions.getState().load(api);
}

// S-SH-4: keep the existing inactive-tab deletion regression.
test("a_deleted_session_loses_its_tab", async () => {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-run"]);
  await setup(api);
  const off = wireStores(api);
  try {
    await open("s-a1", "s-run");
    await api.sessionDelete("s-a1", false);
    expect(useTabs.getState().tabs).toEqual(["s-run"]);
    expect(useUi.getState().currentSessionId).toBe("s-run");
  } finally { off(); }
});

// S-SH-4: D10, deletion uses the same rule as closing a tab (M28-T07: the tab used before it).
test("deleting_the_open_session_selects_the_tab_used_before_it", async () => {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-run", "s-wait"]);
  await setup(api);
  await open("s-a1", "s-run", "s-wait", "s-run");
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
  const a = api.sessions[0]!;
  const b = api.sessions.find(row => row.project_id !== a.project_id)!;
  api.sessions.push({ ...structuredClone(a), id: "same-project" });
  shareWorkspace(api, [b.id, a.id, "same-project"]);
  await setup(api);
  await open(b.id, a.id, "same-project", a.id);
  const off = wireStores(api);
  try {
    api.emit("projects-changed", (await api.projectsList()).filter(project => project.id !== a.project_id));
    expect(useTabs.getState().tabs).toEqual([b.id]);
    expect(useUi.getState().currentSessionId).toBe(b.id);
  } finally { off(); }
});
