import { expect, test } from "vitest";
import { buildPlan, type PlanNode } from "./planModel";

const node = (type: string, ms: number, loops = 1, Plans: unknown[] = []) => ({
  "Node Type": type, "Actual Total Time": ms, "Actual Loops": loops,
  "Plan Rows": 10, "Actual Rows": 10, "Total Cost": ms * 2, Plans,
});
const fixture = () => node("Nested Loop", 100, 1, [node("Seq Scan", 70), node("Index Scan", 2, 10)]);
const plan = (Plan: unknown, execution = 100) => JSON.stringify([{ Plan, "Execution Time": execution, "Planning Time": 2 }]);
const flatten = (nodes: PlanNode[]): PlanNode[] => nodes.flatMap(item => [item, ...flatten(item.children)]);

// S-DB-11
test("own_time_subtracts_children_times_loops", () => {
  const result = buildPlan(plan(fixture()));
  const root = result.roots[0]!;
  expect(root.ownMs).toBe(10);
  expect(root.children[1]!.totalMs).toBe(20);
  expect(root.children[1]!.loops).toBe(10);
  expect(root.ownCost).toBe(56);
  expect(result.executionMs).toBe(100);
  expect(result.planningMs).toBe(2);
});
// S-DB-11
test("hottest_is_max_own_time_not_root", () => {
  const result = buildPlan(plan(fixture()));
  expect(result.hottest).toBe(result.roots[0]!.children[0]!.id);
});
// S-DB-11
test("estimate_ratio_flags_10x_both_ways", () => {
  for (const [estimated, actual, direction] of [[10, 100, "under"], [100, 10, "over"], [0, 12, "under"], [30, 0, "over"]] as const) {
    const root = buildPlan(plan({ ...node("Seq Scan", 1), "Plan Rows": estimated, "Actual Rows": actual })).roots[0]!;
    expect(root.estimate).toEqual({ factor: Math.max(actual, estimated) / Math.max(1, Math.min(actual, estimated)), direction });
    expect(root.actualRows).toBe(actual);
  }
  expect(buildPlan(plan({ ...node("Seq Scan", 1), "Actual Rows": 90 })).roots[0]!.estimate).toBeUndefined();
});
// S-DB-11
test("without_analyze_uses_own_cost", () => {
  const result = buildPlan(JSON.stringify([{ Plan: { "Node Type": "Sort", "Total Cost": 100, Plans: [{ "Node Type": "Seq Scan", "Total Cost": 70 }] } }]));
  expect(result.roots[0]!.ownCost).toBe(30);
  expect(result.roots[0]!.ownMs).toBeUndefined();
  expect(result.roots[0]!.share).toBeCloseTo(.3);
  expect(result.hottest).toBe(result.roots[0]!.children[0]!.id);
});
// S-DB-11
test("reads_filter_index_cond_buffers_loops", () => {
  const root = buildPlan(plan({ ...node("Index Scan", 5, 4), "Relation Name": "orders", "Index Name": "orders_pkey",
    Filter: "a > 1", "Index Cond": "id = 1", "Recheck Cond": "b = 2", "Hash Cond": "x = y", "Merge Cond": "i = j", "Join Filter": "z > 0",
    "Rows Removed by Filter": 3, "Shared Hit Blocks": 12, "Shared Read Blocks": 2, "Temp Read Blocks": 4, "Temp Written Blocks": 5 })).roots[0]!;
  expect(root.conditions).toEqual([
    { label: "filter", text: "a > 1" }, { label: "index_cond", text: "id = 1" }, { label: "recheck", text: "b = 2" },
    { label: "hash_cond", text: "x = y" }, { label: "merge_cond", text: "i = j" }, { label: "join_filter", text: "z > 0" },
  ]);
  expect(root).toMatchObject({ relation: "orders", index: "orders_pkey", loops: 4, planRows: 10, actualRows: 10, removedByFilter: 3,
    buffers: { sharedHit: 12, sharedRead: 2, tempRead: 4, tempWritten: 5 } });
});
// S-DB-11
test("parallel_workers_not_counted_twice", () => {
  const parallel = { ...node("Gather", 100, 1, [node("Aggregate", 80, 3, [node("Parallel Seq Scan", 20, 3)])]), "Workers Launched": 2 };
  const root = buildPlan(plan(parallel)).roots[0]!;
  expect(root.children[0]!.totalMs).toBe(80);
  expect(root.children[0]!.ownMs).toBe(60);
  expect(root.children[0]!.children[0]!.totalMs).toBe(20);
  expect(root.ownMs).toBe(20);
});
// S-DB-11
test("own_values_never_negative", () => {
  const root = buildPlan(plan(node("CTE Scan", 10, 1, [node("InitPlan", 8), node("CTE Scan", 8)]))).roots[0]!;
  expect(root.ownMs).toBe(0);
  expect(root.ownCost).toBe(0);
  expect(root.children[0]!.ownMs).toBe(8);
  for (const item of flatten([root])) { expect(item.ownMs).toBeGreaterThanOrEqual(0); expect(item.ownCost).toBeGreaterThanOrEqual(0); }
});
// S-DB-11
test("share_sums_to_one", () => {
  expect(flatten(buildPlan(plan(fixture())).roots).reduce((sum, item) => sum + item.share, 0)).toBeCloseTo(1);
  expect(flatten(buildPlan(plan(fixture(), 125)).roots).reduce((sum, item) => sum + item.share, 0)).toBeCloseTo(.8);
});

// S-DB-11
test("never_executed_node_has_no_misestimate", () => {
  const root = buildPlan(plan({ ...node("Seq Scan", 0, 0), "Plan Rows": 1000, "Actual Rows": 0 })).roots[0]!;
  expect(root.estimate).toBeUndefined();
});
// S-DB-11
test("gather_does_not_use_or_divide_initplan_and_subplan_loops", () => {
  const root = buildPlan(plan(node("Gather", 100, 1, [
    { ...node("Result", 20), "Parent Relationship": "InitPlan" },
    { ...node("Parallel Seq Scan", 60, 3), "Parent Relationship": "Outer" },
    { ...node("Result", 10), "Parent Relationship": "SubPlan" },
  ]))).roots[0]!;
  expect(root.children.map(child => child.totalMs)).toEqual([20, 60, 10]);
  expect(root.ownMs).toBe(10);
  for (const child of flatten([root])) expect(child.share).toBeLessThanOrEqual(1);
});
// S-DB-11
test("cte_initplan_time_is_not_subtracted_twice_from_parent", () => {
  for (const rootTime of [100, 200]) {
    const result = buildPlan(plan(node("Result", rootTime, 1, [
      { ...node("Seq Scan", 80), "Parent Relationship": "InitPlan", "Subplan Name": "CTE orders" },
      node("CTE Scan", 90),
    ]), rootTime));
    const root = result.roots[0]!;
    expect(root.ownMs).toBe(rootTime - 90);
    expect(result.hottest).toBe(rootTime === 100 ? root.children[1]!.id : root.id);
  }
});
// S-DB-11
test("zero_maximum_has_no_hottest_node", () => {
  expect(buildPlan(plan(node("Seq Scan", 0))).hottest).toBeUndefined();
  expect(buildPlan(JSON.stringify([{ Plan: { "Node Type": "Seq Scan", "Total Cost": 0 } }])).hottest).toBeUndefined();
});
// S-DB-11
test("reads_local_buffer_counters", () => {
  expect(buildPlan(plan({ ...node("Seq Scan", 1), "Local Hit Blocks": 7, "Local Read Blocks": 3 })).roots[0]!.buffers)
    .toMatchObject({ localHit: 7, localRead: 3 });
});
