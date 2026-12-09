import { expect, test } from "vitest";
import { screen } from "@testing-library/react";
import { createElement } from "react";
import type { GitStatus } from "../../bindings/GitStatus";
import { renderWithApi } from "../../test/render";
import { DiffView } from "./DiffView";
import { DIFF_RENDER_LIMIT, groupFiles, parseUnifiedDiff, reconcile, visibleLines } from "./diff";

// S-CG-2
test("diff_hides_git_headers_but_keeps_a_rename_note", () => {
  const text = [
    "diff --git a/old.sql b/new.sql", "similarity index 82%", "rename from old.sql", "rename to new.sql",
    "index abc..def 100644", "--- a/old.sql", "+++ b/new.sql", "@@ -1 +1 @@", "-SELECT 1;", "+SELECT 2;",
  ].join("\n");
  renderWithApi(createElement(DiffView, { path: "new.sql", lines: visibleLines(parseUnifiedDiff(text)), limit: DIFF_RENDER_LIMIT, error: null }));
  const diff = screen.getByRole("region");
  expect(diff).not.toHaveTextContent(/diff --git|similarity index|index abc|--- a\/|\+\+\+ b\//);
  expect(diff.querySelectorAll(".dl.note")).toHaveLength(1);
  expect(diff.querySelector(".dl.note")).toHaveTextContent("old.sql → new.sql");
  expect(diff).toHaveTextContent("SELECT 2;");
});

// S-CG-2
test("a mode change and binary patch share one muted summary", () => {
  const text = "diff --git a/x b/x\nold mode 100644\nnew mode 100755\nGIT binary patch\nliteral 4\nABCDE\n";
  renderWithApi(createElement(DiffView, { path: "x", lines: visibleLines(parseUnifiedDiff(text)), limit: DIFF_RENDER_LIMIT, error: null }));
  const diff = screen.getByRole("region");
  expect(diff.querySelectorAll(".dl.note")).toHaveLength(1);
  expect(diff.querySelector(".dl.note")).toHaveTextContent("100644 → 100755");
  expect(diff.querySelector(".dl.note")).toHaveTextContent("Tệp nhị phân");
  expect(diff).not.toHaveTextContent(/old mode|new mode|literal|ABCDE/);
});

// S-CG-2
test("parse_unified_diff_numbers_lines", () => {
  const d = parseUnifiedDiff("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n");
  expect(d.map(l => l.kind)).toEqual(["meta", "meta", "meta", "hunk", "ctx", "del", "add"]);
  expect(d[4]).toMatchObject({ oldNo: 1, newNo: 1, text: "a" });
  expect(d[5]).toMatchObject({ oldNo: 2, text: "b" });
  expect(d[6]).toMatchObject({ newNo: 2, text: "c" });
});

test("parse_unified_diff_handles_crlf_binary_and_no_newline", () => {
  const d = parseUnifiedDiff("@@ -1 +1 @@\r\n-a\r\n+b\r\n\\ No newline at end of file\r\nBinary files a/i.png and b/i.png differ\n");
  expect(d[1]).toMatchObject({ kind: "del", text: "a" }); // no trailing \r
  expect(d[3]!.kind).toBe("note");
  expect(d[4]!.kind).toBe("note");
});

test("group_files_puts_partially_staged_in_both", () => {
  const g = groupFiles({
    branch: "main",
    upstream: null,
    ahead: 0,
    behind: 0,
    files: [
      { path: "a", index: "M", worktree: "M", renamed_from: null },
      { path: "n", index: "?", worktree: "?", renamed_from: null },
    ],
  });
  expect(g.staged.map(f => f.path)).toEqual(["a"]);
  expect(g.changes.map(f => f.path)).toEqual(["a"]);
  expect(g.untracked.map(f => f.path)).toEqual(["n"]);
});

// ---- extras beyond the plan ----
test("a new file's hunk starts at line 1 and has no old numbers; an empty diff has no lines", () => {
  const d = parseUnifiedDiff("diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+one\n+two");
  expect(d.map(l => l.kind)).toEqual(["meta", "meta", "meta", "meta", "hunk", "add", "add"]);
  expect(d[5]).toMatchObject({ newNo: 1, text: "one" });
  expect(d[5]!.oldNo).toBeUndefined();
  expect(d[6]).toMatchObject({ newNo: 2, text: "two" });
  expect(parseUnifiedDiff("")).toEqual([]);
});

test("every hunk renumbers from its own header, and text that looks like a file header inside a hunk is still a change", () => {
  const d = parseUnifiedDiff("@@ -1,2 +1,2 @@ function f()\n a\n--- b\n+++ c\n@@ -40,2 +40,3 @@\n x\n+y\n z");
  expect(d.map(l => l.kind)).toEqual(["hunk", "ctx", "del", "add", "hunk", "ctx", "add", "ctx"]);
  expect(d[2]).toMatchObject({ kind: "del", text: "-- b", oldNo: 2 });
  expect(d[3]).toMatchObject({ kind: "add", text: "++ c", newNo: 2 });
  expect(d[5]).toMatchObject({ oldNo: 40, newNo: 40 });
  expect(d[6]).toMatchObject({ newNo: 41 });
  expect(d[7]).toMatchObject({ oldNo: 41, newNo: 42 });
});

test("a second file header after a hunk goes back to meta lines", () => {
  const d = parseUnifiedDiff("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\ndiff --git a/y b/y\n--- a/y\n+++ b/y\n@@ -1 +1 @@\n-c\n+d");
  expect(d.map(l => l.kind)).toEqual(["meta", "meta", "meta", "hunk", "del", "add", "meta", "meta", "meta", "hunk", "del", "add"]);
});

test("a blank line inside a hunk is a blank context line", () => {
  const d = parseUnifiedDiff("@@ -1,3 +1,3 @@\n a\n\n b");
  expect(d.map(l => [l.kind, l.text])).toEqual([["hunk", "@@ -1,3 +1,3 @@"], ["ctx", "a"], ["ctx", ""], ["ctx", "b"]]);
});

test("group_files keeps order, shows a rename once as staged, and puts an unmerged file in both groups", () => {
  const status: GitStatus = {
    branch: "x",
    upstream: null,
    ahead: 0,
    behind: 0,
    files: [
      { path: "new name.md", index: "R", worktree: ".", renamed_from: "old name.md" },
      { path: "gone.txt", index: ".", worktree: "D", renamed_from: null },
      { path: "conflict.txt", index: "U", worktree: "U", renamed_from: null },
      { path: "new.txt", index: "A", worktree: ".", renamed_from: null },
    ],
  };
  const g = groupFiles(status);
  expect(g.staged.map(f => f.path)).toEqual(["new name.md", "conflict.txt", "new.txt"]);
  expect(g.changes.map(f => f.path)).toEqual(["gone.txt", "conflict.txt"]);
  expect(g.untracked).toEqual([]);
  expect(groupFiles({ ...status, files: [] })).toEqual({ staged: [], changes: [], untracked: [] });
});

// S-DT-3
test("reconcile keeps a picked file where it is, follows it to the list it moved to, and lets go of it once it is not changed", () => {
  const status = (files: GitStatus["files"]): GitStatus => ({ branch: "main", upstream: null, ahead: 0, behind: 0, files });
  const f = (path: string, index: string, worktree: string) => ({ path, index, worktree, renamed_from: null });
  const changes = { group: "changes", path: "b" } as const;
  expect(reconcile(null, status([f("b", ".", "M")]))).toBeNull();
  expect(reconcile(changes, status([f("b", ".", "M")]))).toBe(changes); // untouched: the same object, nothing to re-render
  expect(reconcile(changes, status([f("b", "M", ".")]))).toEqual({ group: "staged", path: "b" }); // staged: it moved
  expect(reconcile({ group: "staged", path: "b" }, status([f("b", "M", "M")]))).toEqual({ group: "staged", path: "b" }); // a partly staged file stays on its side
  expect(reconcile({ group: "untracked", path: "n" }, status([f("n", "A", ".")]))).toEqual({ group: "staged", path: "n" });
  expect(reconcile(changes, status([f("other", ".", "M")]))).toBeNull(); // committed or discarded
  expect(reconcile(changes, status([]))).toBeNull();
});
