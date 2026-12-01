import { expect, test } from "vitest";
import type { SessionState } from "../../bindings/SessionState";
import { mkSession } from "../../test/factories";
import { filterGrid, gridColumns } from "./layout";

// S-SV-1
test("grid_columns_by_count", () => {
  expect([1, 4, 5, 9, 10, 16, 17, 40].map(gridColumns)).toEqual([2, 2, 3, 3, 4, 4, 5, 5]);
  expect(gridColumns(0)).toBe(2);
});

const STATES: SessionState[] = ["starting", "working", "needs_permission", "waiting_input", "error", "done", "sleeping", "exited"];
/** One session per state on the local host, two more (an unread turn that ended, and a working one) on another host. */
const sessions = [
  ...STATES.map(state => mkSession({ id: state, state, host_id: "local" })),
  mkSession({ id: "unread", state: "waiting_input", unread: true, host_id: "local" }),
  mkSession({ id: "other-working", state: "working", host_id: "wsl:Ubuntu" }),
  mkSession({ id: "other-done", state: "done", host_id: "wsl:Ubuntu" }),
];
const ids = (list: { id: string }[]) => list.map(s => s.id).sort();

// S-SV-1
test("filter_grid_excludes_done_and_applies_host", () => {
  expect(ids(filterGrid(sessions, "all", null))).toEqual(["error", "exited", "needs_permission", "other-working", "sleeping", "starting", "unread", "waiting_input", "working"]);
  expect(ids(filterGrid(sessions, "all", "wsl:Ubuntu"))).toEqual(["other-working"]);
  expect(ids(filterGrid(sessions, "all", "local"))).not.toContain("other-working");
  expect(filterGrid(sessions, "all", "nowhere")).toEqual([]);
});

// S-SV-2
test("the need-you pill holds what asks for the user: a permission, an error, a turn that ended unseen", () => {
  expect(ids(filterGrid(sessions, "need", null))).toEqual(["error", "needs_permission", "unread"]);
  // a turn the user has already seen waits for them without asking
  expect(ids(filterGrid(sessions, "need", null))).not.toContain("waiting_input");
});

// S-SV-2
test("the running pill holds working sessions and the sleeping pill sleeping ones, on any host", () => {
  expect(ids(filterGrid(sessions, "running", null))).toEqual(["other-working", "working"]);
  expect(ids(filterGrid(sessions, "running", "local"))).toEqual(["working"]);
  expect(ids(filterGrid(sessions, "sleeping", null))).toEqual(["sleeping"]);
});

test("the panes come needs-you first, then what works, then the quiet ones, the newest first within a kind", () => {
  const list = [
    mkSession({ id: "quiet-old", state: "waiting_input", updated_at: "2026-11-16T08:00:00Z" }),
    mkSession({ id: "run", state: "working", updated_at: "2026-11-16T09:00:00Z" }),
    mkSession({ id: "perm-old", state: "needs_permission", updated_at: "2026-11-16T07:00:00Z" }),
    mkSession({ id: "quiet-new", state: "waiting_input", updated_at: "2026-11-16T10:00:00Z" }),
    mkSession({ id: "err", state: "error", updated_at: "2026-11-16T06:00:00Z" }),
    mkSession({ id: "perm-new", state: "needs_permission", updated_at: "2026-11-16T07:30:00Z" }),
    mkSession({ id: "sleep", state: "sleeping" }),
  ];
  expect(filterGrid(list, "all", null).map(s => s.id)).toEqual(["perm-new", "perm-old", "err", "run", "quiet-new", "quiet-old", "sleep"]);
});

test("filterGrid does not reorder or change the list it is given", () => {
  const list = [mkSession({ id: "b", state: "sleeping" }), mkSession({ id: "a", state: "needs_permission" })];
  const copy = structuredClone(list);
  filterGrid(list, "all", null);
  expect(list).toEqual(copy);
});

// S-VI-9, S-VI-11
test("columns_never_under_340px", async () => {
  const layout = await import("./layout");
  // Assert the new public interface exists before calling it: RED is an assertion, never an import error.
  const { gridColumnsFor, GAP } = layout as typeof layout & { gridColumnsFor?: (n: number, width: number) => number; GAP?: number };
  expect(gridColumnsFor).toBeTypeOf("function");
  expect(GAP).toBe(12);
  for (const [n, width, expected] of [[1, 340, 1], [4, 691, 1], [4, 692, 2], [9, 1043, 2], [9, 1044, 3], [16, 1396, 4], [30, 1748, 5], [30, 960, 2], [30, 1280, 3], [30, 1440, 4], [4, 200, 1], [0, 960, 2]]) {
    const columns = gridColumnsFor!(n!, width!);
    expect(columns, `${n} panes / ${width}px`).toBe(expected);
    if (width! >= 340) expect((width! - 12 * (columns - 1)) / columns).toBeGreaterThanOrEqual(340);
  }
});
