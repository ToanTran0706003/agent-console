import { expect, it } from "vitest";
import { leaves, move, reconcile, resize, split } from "./panes";

it("splits the active tab once, retains nested selections and prunes emptied siblings", () => {
  const root = reconcile(undefined, ["a", "b", "c"], "c");
  const pair = split(root, root.focus, "right");
  expect(leaves(pair.tree).map(l => l.ids)).toEqual([["a", "b"], ["c"]]);
  const nested = split(pair, leaves(pair.tree)[0]!.key, "down");
  expect(leaves(nested.tree).map(l => l.ids)).toEqual([["a"], ["b"], ["c"]]);
  const added = reconcile(nested, ["c", "a", "d", "b"], "d");
  expect(leaves(added.tree).map(l => l.ids)).toEqual([["a"], ["d", "b"], ["c"]]);
  const pruned = reconcile(added, ["a", "c"], "c");
  expect(leaves(pruned.tree).map(l => l.active)).toEqual(["a", "c"]);
  expect(pruned.focus).toBe(leaves(pruned.tree)[1]!.key);
  expect(leaves(reconcile(pruned, [], null).tree).map(l => l.ids)).toEqual([[]]);
});

it("supports one empty drop target, moving and bounded resize", () => {
  const root = reconcile(undefined, ["a"], "a");
  const pair = split(root, root.focus, "down");
  expect(leaves(reconcile(pair, ["a"], "a").tree).map(l => l.ids)).toEqual([[], ["a"]]);
  const moved = move(pair, "a", root.focus);
  expect(leaves(moved.tree).map(l => l.ids)).toEqual([["a"]]);
  expect(resize(pair, pair.tree.key, 2).tree).toMatchObject({ fraction: .85 });
  expect(resize(pair, pair.tree.key, -1).tree).toMatchObject({ fraction: .15 });
  expect(move(pair, "missing", root.focus)).toBe(pair);
  expect(move(pair, "a", "missing")).toBe(pair);
});
