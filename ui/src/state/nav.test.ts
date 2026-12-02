import { afterEach, beforeEach, expect, test } from "vitest";
import { subscribeNav, useNav } from "./nav";
import { useTabs } from "./tabs";
import { useSessions } from "./sessions";
import { FakeApi } from "../ipc/fake";

let off: () => void;
beforeEach(async () => {
  off = subscribeNav();
  useNav.getState().reset();
  useTabs.getState().reset();
  await useSessions.getState().load(new FakeApi());
  useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, id: "other" });
  for (const id of ["s-run", "s-wait", "s-a1"]) useTabs.getState().open(id);
});
afterEach(() => off());
const visit = (...ids: string[]) => ids.forEach(id => useNav.getState().push(id));

// S-SH-5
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
  useTabs.getState().close("s-wait");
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
  useTabs.getState().close("s-wait");
  expect(useNav.getState().history).toEqual(["s-run"]);
  expect(useNav.getState().canBack).toBe(false);
});
