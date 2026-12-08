import { afterEach, beforeEach, expect, test } from "vitest";
import { subscribeNav, useNav } from "./nav";
import { useTabs } from "./tabs";
import { useSessions } from "./sessions";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";

let off: () => void;
beforeEach(async () => {
  off = subscribeNav();
  useNav.getState().reset();
  useTabs.getState().reset();
  const api = new FakeApi();
  api.sessions.push({ ...structuredClone(api.sessions.find(session => session.id === "s-run")!), id: "other" });
  setCurrentApi(api);
  await useSessions.getState().load(api);
  for (const id of ["s-run", "s-wait", "s-a1"]) useTabs.getState().open(id);
  await new Promise(resolve => setTimeout(resolve, 0)); // the core has answered: each session's tab is in its workspace
});
afterEach(() => off());
const visit = (...ids: string[]) => ids.forEach(id => useNav.getState().push(id));

// S-SH-5 (M28-T07): each session here is a workspace of its own; back and forward cross them
test("history_back_and_forward_follow_visits", () => {
  visit("s-run", "s-wait", "s-a1", "s-a1");
  expect(useNav.getState().history).toEqual(["s-run", "s-wait", "s-a1"]);
  expect(useNav.getState().back()).toBe("s-wait");
  expect(useNav.getState().back()).toBe("s-run");
  expect(useNav.getState().back()).toBeNull();
  expect(useNav.getState().forward()).toBe("s-wait");
});
// S-SH-5
test("a_new_visit_drops_the_forward_entries", () => {
  visit("s-run", "s-wait", "s-a1");
  useNav.getState().back();
  visit("s-run");
  expect(useNav.getState().history).toEqual(["s-run", "s-wait", "s-run"]);
  expect(useNav.getState().canForward).toBe(false);
});
// S-SH-5
test("history_skips_closed_tabs_and_deleted_sessions", () => {
  useTabs.getState().open("other");
  visit("s-run", "s-wait", "s-a1", "other");
  useTabs.getState().closeMany(["s-wait"]);
  useSessions.getState().remove("s-a1");
  expect(useNav.getState().back()).toBe("s-run");
  expect(useNav.getState().history).toEqual(["s-run", "other"]);
});
// S-SH-5
test("history_is_capped_at_50", () => {
  for (let i = 0; i < 70; i++) visit(i % 2 ? "s-run" : "s-wait");
  expect(useNav.getState().history).toHaveLength(50);
  expect(useNav.getState().cursor).toBe(49);
});

// S-SH-5: pruning an intervening tab must not leave two equal neighbours.
test("pruning_collapses_equal_neighbour_visits", () => {
  visit("s-run", "s-wait", "s-run");
  useTabs.getState().closeMany(["s-wait"]);
  expect(useNav.getState().history).toEqual(["s-run"]);
  expect(useNav.getState().canBack).toBe(false);
});
