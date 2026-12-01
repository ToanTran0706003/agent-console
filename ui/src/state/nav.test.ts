import { beforeEach, expect, test } from "vitest";
import { findTarget, MAX_HISTORY, useNav } from "./nav";

const all = () => true;
const live = (...ids: string[]) => (id: string) => ids.includes(id);
const visit = (...ids: string[]) => { for (const id of ids) useNav.getState().push(id); };
const state = () => useNav.getState();

beforeEach(() => state().reset());

// S-SH-5: back and forward follow the visits
test("history_back_and_forward_follow_visits", () => {
  visit("a", "b", "c");
  expect(state().history).toEqual(["a", "b", "c"]);
  expect(state().step(-1, all)).toBe("b");
  expect(state().step(-1, all)).toBe("a");
  expect(state().step(-1, all)).toBeNull();
  expect(state().cursor).toBe(0);
  expect(state().step(1, all)).toBe("b");
  expect(state().step(1, all)).toBe("c");
  expect(state().step(1, all)).toBeNull();
  expect(state().cursor).toBe(2);
});

// S-SH-5: a visit after a step drops the entries that were ahead
test("a_new_visit_drops_the_forward_entries", () => {
  visit("a", "b", "c");
  state().step(-1, all);
  visit("d");
  expect(state().history).toEqual(["a", "b", "d"]);
  expect(state().step(1, all)).toBeNull();
  expect(state().step(-1, all)).toBe("b");
});

// S-SH-5: no two equal neighbours, which is also why a step that lands on its entry does not push it again
test("a_visit_to_the_entry_shown_is_not_pushed_twice", () => {
  visit("a", "a", "b", "b");
  expect(state().history).toEqual(["a", "b"]);
  state().step(-1, all);
  visit("a");
  expect(state().history).toEqual(["a", "b"]);
  expect(state().cursor).toBe(0);
});

// S-SH-5: an entry whose tab was closed, or whose session was deleted, is skipped and dropped
test("history_skips_closed_tabs_and_deleted_sessions", () => {
  visit("a", "b", "c", "d");
  expect(state().step(-1, live("a", "d"))).toBe("a");
  expect(state().history).toEqual(["a", "d"]);
  expect(state().cursor).toBe(0);
  expect(state().step(1, live("a", "d"))).toBe("d");
  // nothing live behind the current entry: no move
  visit("e");
  expect(state().step(-1, live("e"))).toBeNull();
  expect(state().history).toEqual(["a", "d", "e"]);
});

// S-SH-5: at most 50 entries, the oldest go first
test("history_is_capped_at_50", () => {
  for (let i = 0; i < 60; i++) visit(`s-${i}`);
  expect(state().history).toHaveLength(MAX_HISTORY);
  expect(state().history[0]).toBe("s-10");
  expect(state().history.at(-1)).toBe("s-59");
  expect(state().cursor).toBe(MAX_HISTORY - 1);
});

// S-SH-5: the pure part, which the buttons use to know whether they are disabled
test("find_target_skips_entries_that_are_not_live", () => {
  expect(findTarget(["a", "b", "c"], 2, -1, live("a", "c"))).toBe(0);
  expect(findTarget(["a", "b", "c"], 0, 1, live("a", "c"))).toBe(2);
  expect(findTarget(["a", "b", "c"], 0, -1, all)).toBeNull();
  expect(findTarget(["a", "b", "c"], 2, 1, all)).toBeNull();
  expect(findTarget([], -1, 1, all)).toBeNull();
});
