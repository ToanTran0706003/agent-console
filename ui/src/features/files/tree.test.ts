// The Files tab's pure parts: which rows the tree shows, what marks a changed file, how a path is made absolute.
import { expect, test } from "vitest";
import type { FileEntry } from "../../bindings/FileEntry";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import type { GitStatus } from "../../bindings/GitStatus";
import { absolutePath, formatSize, isMarkdown, isSameFile, marksOf, rowKey, rowsOf, rowsOfPaths } from "./tree";
import { setLanguage } from "../../i18n";

// S-DT-4
test("folder pages cap visible entries independently, including the root", () => {
  setLanguage("vi");
  const entries = Array.from({ length: 1200 }, (_, i) => file(`src/f${i}`));
  const dirs = { "": [dir("src")], src: entries };
  const open = new Set(["src"]);
  expect(rowsOf(dirs, open)).toHaveLength(502);
  expect(rowsOf(dirs, open).at(-1)).toEqual({ kind: "more", path: "\u0000more:src", dir: "src", depth: 1, rest: 700 });
  expect(rowsOf(dirs, open, true, new Map([["src", 1000]]))).toHaveLength(1002);
  expect(rowsOf(dirs, open, true, new Map([["src", 1000]])).at(-1)).toMatchObject({ kind: "more", rest: 200 });
  expect(rowsOf(dirs, open, true, new Map([["src", 1500]]))).toHaveLength(1201);
  expect(rowsOf({ "": entries }, new Set())).toHaveLength(501);
  expect(rowsOf({ "": entries.map((e, i) => ({ ...e, ignored: i < 800 })) }, new Set(), false)).toHaveLength(400);
  const nested = rowsOf({ "": [dir("src"), ...entries], src: entries }, open);
  expect(nested[1]?.path).toBe("src/f0");
  expect(nested[501]).toMatchObject({ kind: "more", dir: "src", rest: 700 });
  expect(nested.at(-1)).toMatchObject({ kind: "more", dir: "", rest: 701 });
});

const dir = (path: string): FileEntry => ({ name: path.split("/").at(-1)!, path, kind: "dir", ignored: false });
const file = (path: string): FileEntry => ({ name: path.split("/").at(-1)!, path, kind: "file", ignored: false });
const status = (...files: [string, string, string][]): GitStatus => ({
  branch: "main",
  upstream: null,
  ahead: 0,
  behind: 0,
  files: files.map(([path, index, worktree]): GitFileStatus => ({ path, index, worktree, renamed_from: null })),
});

// S-SE-8
test("hiding an ignored open folder removes all its descendants, and hiding a nested file preserves its siblings", () => {
  const dirs = {
    "": [{ ...dir("dist"), ignored: true }, dir("src")],
    dist: [{ ...file("dist/bundle.js"), ignored: true }],
    src: [{ ...file("src/build.log"), ignored: true }, file("src/main.rs")],
  };
  const open = new Set(["dist", "src"]);
  expect(rowsOf(dirs, open, false).map(row => row.path)).toEqual(["src", "src/main.rs"]);
  expect(rowsOf(dirs, open).filter(row => row.kind !== "more" && row.ignored).map(row => row.path)).toEqual(["dist", "dist/bundle.js", "src/build.log"]);
});

// S-DT-4
test("the rows are the loaded entries, with the entries of each open folder right under it", () => {
  const dirs = { "": [dir("src"), dir("docs"), file("a.md")], src: [dir("src/q"), file("src/m.rs")], "src/q": [file("src/q/o.sql")] };
  expect(rowsOf(dirs, new Set()).map(r => [r.path, r.depth, r.kind !== "more" && r.open])).toEqual([
    ["src", 0, false],
    ["docs", 0, false],
    ["a.md", 0, false],
  ]);
  expect(rowsOf(dirs, new Set(["src", "src/q"])).map(r => [r.path, r.depth, r.kind !== "more" && r.open])).toEqual([
    ["src", 0, true],
    ["src/q", 1, true],
    ["src/q/o.sql", 2, false],
    ["src/m.rs", 1, false],
    ["docs", 0, false],
    ["a.md", 0, false],
  ]);
});

// S-DT-4
test("an open folder whose entries have not arrived yet shows none, and nothing is shown before the root arrives", () => {
  expect(rowsOf({ "": [dir("src")] }, new Set(["src"])).map(r => [r.path, r.kind !== "more" && r.open])).toEqual([["src", true]]);
  expect(rowsOf({}, new Set())).toEqual([]);
});

// S-DT-4
test("a file never has open rows below it, even if its path is in the open set", () => {
  expect(rowsOf({ "": [file("a.md")], "a.md": [file("a.md/x")] }, new Set(["a.md"])).map(r => r.path)).toEqual(["a.md"]);
});

// S-DT-5
test("the filter's paths become a tree: folders first, files by name, every folder open", () => {
  const rows = rowsOfPaths(["src/queries/report.sql", "README.md", "src/queries/Orders.sql", "src/main.rs", "docs/x.md"]);
  expect(rows.map(r => [r.path, r.kind, r.depth, r.open])).toEqual([
    ["docs", "dir", 0, true],
    ["docs/x.md", "file", 1, false],
    ["src", "dir", 0, true],
    ["src/queries", "dir", 1, true],
    ["src/queries/Orders.sql", "file", 2, false],
    ["src/queries/report.sql", "file", 2, false],
    ["src/main.rs", "file", 1, false],
    ["README.md", "file", 0, false],
  ]);
  expect(rows.find(r => r.path === "src/queries")!.name).toBe("queries");
  expect(rowsOfPaths([])).toEqual([]);
});

// S-DT-4
test("a changed file is marked with its worktree letter, or its index letter when the worktree has none", () => {
  const marks = marksOf(status(["a.rs", "M", "."], ["b.rs", ".", "M"], ["c.rs", "M", "M"], ["new.txt", "?", "?"], ["gone.rs", ".", "D"], ["moved.rs", "R", "."]));
  expect(Object.fromEntries(marks.files)).toEqual({ "a.rs": "M", "b.rs": "M", "c.rs": "M", "new.txt": "?", "gone.rs": "D", "moved.rs": "R" });
  expect(marksOf(null).files.size).toBe(0);
});

// S-DT-4
test("every folder above a changed file is marked too, and no other", () => {
  const marks = marksOf(status(["src/queries/o.sql", ".", "M"], ["docs/n.md", "?", "?"], ["top.md", ".", "M"]));
  expect([...marks.dirs].sort()).toEqual(["docs", "src", "src/queries"]);
});

// S-DT-8
test("a path from the root becomes an absolute one with the slash the folder's own path uses", () => {
  expect(absolutePath("C:\\code\\proj\\.worktrees\\x", "src/queries/o.sql")).toBe("C:\\code\\proj\\.worktrees\\x\\src\\queries\\o.sql");
  expect(absolutePath("C:\\code\\proj\\", "a.md")).toBe("C:\\code\\proj\\a.md");
  expect(absolutePath("/home/me/proj", "src/a.rs")).toBe("/home/me/proj/src/a.rs");
  expect(absolutePath("/home/me/proj/", "a.rs")).toBe("/home/me/proj/a.rs");
  expect(absolutePath("C:\\code\\proj", "")).toBe("C:\\code\\proj");
});

// S-DT-7
test("only markdown files are shown rendered", () => {
  for (const path of ["README.md", "docs/ghi chú.MD", "a.markdown"]) expect(isMarkdown(path), path).toBe(true);
  for (const path of ["a.mdx", "md", "notes.txt", "src/md.rs", "x.md.bak"]) expect(isMarkdown(path), path).toBe(false);
});

// S-DT-7
test("a size reads in bytes, KB or MB with one decimal, the decimal sign of the language", () => {
  expect(formatSize(0, "en")).toBe("0 B");
  expect(formatSize(1023, "en")).toBe("1023 B");
  expect(formatSize(4096, "en")).toBe("4.0 KB");
  expect(formatSize(4096, "vi")).toBe("4,0 KB");
  expect(formatSize(1048576 + 1, "en")).toBe("1.0 MB");
  expect(formatSize(5 * 1048576, "vi")).toBe("5,0 MB");
  expect(formatSize(1536 * 1024, "en")).toBe("1.5 MB");
  expect(formatSize(1073741824 - 1, "en")).toBe("1,024.0 MB");
  expect(formatSize(4.5 * 1073741824, "vi")).toBe("4,5 GB"); // a distro export
});

// S-DT-10
test("a folder whose only entry is a folder is one row, named by the whole chain, and it is the deepest folder that opens and shuts", () => {
  const dirs = {
    "": [dir("web"), file("a.md")],
    web: [dir("web/app")],
    "web/app": [dir("web/app/ui")],
    "web/app/ui": [file("web/app/ui/Button.tsx"), file("web/app/ui/Input.tsx")],
  };
  const shut = rowsOf(dirs, new Set());
  expect(shut.map(r => r.kind !== "more" && [r.path, r.name, r.depth, r.open])).toEqual([
    ["web/app/ui", "web/app/ui", 0, false],
    ["a.md", "a.md", 0, false],
  ]);
  const open = rowsOf(dirs, new Set(["web/app/ui"]));
  expect(open.map(r => [r.path, r.depth])).toEqual([
    ["web/app/ui", 0],
    ["web/app/ui/Button.tsx", 1],
    ["web/app/ui/Input.tsx", 1],
    ["a.md", 0],
  ]);
  // the open state of the folders in the middle does not matter: only the deepest says whether the row is open
  expect(rowsOf(dirs, new Set(["web", "web/app"]))[0]).toMatchObject({ path: "web/app/ui", open: false });
});

// S-DT-10
test("only what has been read can be merged: the chain ends at the first folder whose entries are not here", () => {
  expect(rowsOf({ "": [dir("web")] }, new Set()).map(r => [r.path, r.kind !== "more" && r.name])).toEqual([["web", "web"]]);
  const half = { "": [dir("web")], web: [dir("web/app")] };
  expect(rowsOf(half, new Set()).map(r => [r.path, r.kind !== "more" && r.name])).toEqual([["web/app", "web/app"]]);
  expect(rowsOf(half, new Set(["web/app"])).map(r => [r.path, r.depth, r.kind !== "more" && r.open])).toEqual([["web/app", 0, true]]);
});

// S-DT-10
test("a folder with two entries, an empty one and one whose only entry is a file end a chain, and a chain is a row of its own among its siblings", () => {
  const dirs = {
    "": [dir("a"), dir("b"), dir("c"), dir("d")],
    a: [dir("a/x"), file("a/y.txt")],
    b: [file("b/only.txt")],
    c: [],
    d: [dir("d/e")],
    "d/e": [dir("d/e/f"), dir("d/e/g")],
  };
  expect(rowsOf(dirs, new Set()).map(r => [r.path, r.kind !== "more" && r.name])).toEqual([
    ["a", "a"],
    ["b", "b"],
    ["c", "c"],
    ["d/e", "d/e"],
  ]);
});

// S-DT-10, S-SE-8
test("the chain is of what is shown: an ignored entry that is hidden does not keep it apart, and a shown one does; a merged row is ignored when any of its folders is", () => {
  const dirs = {
    "": [dir("web")],
    web: [dir("web/app"), { ...file("web/x.log"), ignored: true }],
    "web/app": [{ ...dir("web/app/dist"), ignored: true }],
    "web/app/dist": [file("web/app/dist/a.js")],
  };
  expect(rowsOf(dirs, new Set(), false).map(r => [r.path, r.kind !== "more" && r.name])).toEqual([["web/app", "web/app"]]);
  const shown = rowsOf(dirs, new Set(), true);
  expect(shown.map(r => [r.path, r.kind !== "more" && r.name])).toEqual([["web", "web"]]);
  const all = { ...dirs, web: [dir("web/app")] };
  expect(rowsOf(all, new Set(), true)[0]).toMatchObject({ path: "web/app/dist", name: "web/app/dist", ignored: true });
});

// S-DT-6, S-DT-10
test("a merged row keeps the identity of the folder it starts at, so the row that has the focus is the same row when the chain grows or breaks", () => {
  const dirs = { "": [dir("web")], web: [dir("web/app")], "web/app": [file("web/app/a.txt")] };
  const before = rowsOf({ "": [dir("web")] }, new Set());
  const merged = rowsOf(dirs, new Set());
  const broken = rowsOf({ ...dirs, "web/app": [file("web/app/a.txt"), file("web/app/b.txt")] }, new Set());
  expect(before.map(rowKey)).toEqual(["web"]);
  expect(merged.map(rowKey)).toEqual(["web"]);
  expect(merged.map(r => r.path)).toEqual(["web/app"]);
  expect(rowKey(rowsOf({ "": [dir("web")], web: [file("web/a"), file("web/b")] }, new Set())[0]!)).toBe("web");
  expect(broken.map(rowKey)).toEqual(["web"]);
  const more = rowsOf({ "": Array.from({ length: 501 }, (_, i) => file(`f${i}`)) }, new Set()).at(-1)!;
  expect(rowKey(more)).toBe(more.path);
});

// S-DT-9
test("isSameFile: a path an agent named is the file by its relative or its full name, with either slash and in any case, and nothing else", () => {
  const root = "C:\\work\\.worktrees\\app\\fix";
  expect(isSameFile("assets/logo.png", "assets/logo.png", root)).toBe(true);
  expect(isSameFile("./assets/logo.png", "assets/logo.png", root)).toBe(true);
  expect(isSameFile("assets\\logo.png", "assets/logo.png", root)).toBe(true);
  expect(isSameFile("C:\\work\\.worktrees\\app\\fix\\assets\\logo.png", "assets/logo.png", root)).toBe(true);
  expect(isSameFile("c:/WORK/.worktrees/app/fix/Assets/Logo.PNG", "assets/logo.png", `${root}\\`)).toBe(true);
  expect(isSameFile("assets/logo.png.bak", "assets/logo.png", root)).toBe(false);
  expect(isSameFile("other/assets/logo.png", "assets/logo.png", root)).toBe(false);
  expect(isSameFile("C:\\work\\.worktrees\\app\\fix2\\assets\\logo.png", "assets/logo.png", root)).toBe(false);
  expect(isSameFile("C:\\elsewhere\\assets\\logo.png", "assets/logo.png", root)).toBe(false);
});
