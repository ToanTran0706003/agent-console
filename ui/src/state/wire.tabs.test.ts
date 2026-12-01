import { afterEach, beforeEach, expect, test } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "./sessions";
import { useTabs } from "./tabs";
import { useUi } from "./ui";
import { wireStores } from "./wire";

let api: FakeApi;
let off: () => void;

beforeEach(async () => {
  api = new FakeApi();
  setCurrentApi(api);
  useUi.getState().reset();
  useTabs.getState().reset();
  off = wireStores(api);
  await useSessions.getState().load(api);
});
afterEach(() => off());

// S-SH-4: a session that is deleted takes its tab with it
test("a_deleted_session_loses_its_tab", async () => {
  useUi.getState().openSession("s-a1");
  useUi.getState().openSession("s-run");
  await api.sessionDelete("s-a1", false);
  expect(useTabs.getState().tabs).toEqual(["s-run"]);
  expect(useUi.getState().currentSessionId).toBe("s-run");
});

// S-SH-4: when it was the open one the home screen shows, as before
test("deleting_the_open_session_shows_home_and_drops_its_tab", async () => {
  useUi.getState().openSession("s-a1");
  useUi.getState().openSession("s-run");
  await api.sessionDelete("s-run", false);
  expect(useTabs.getState().tabs).toEqual(["s-a1"]);
  expect(useUi.getState().currentSessionId).toBeNull();
});
