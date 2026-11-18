// The fake's Files tab (S-DT-4..7) behaves as the core's `files.rs` does: the same order, the same refusals, the same words.
import { expect, test } from "vitest";
import { FakeApi } from "./fake";

const SID = "s-run";

// S-SE-8
test("fake ignored folders and descendants carry flags while other entries remain unignored", async () => {
  const api = new FakeApi();
  const root = await api.filesList(SID, "");
  for (const name of ["dist", "node_modules"]) {
    expect(root.find(entry => entry.name === name)).toMatchObject({ kind: "dir", ignored: true });
    const children = await api.filesList(SID, name);
    expect(children.length).toBeGreaterThan(0);
    expect(children.every(entry => "ignored" in entry && entry.ignored === true)).toBe(true);
  }
  expect(root.find(entry => entry.name === "README.md")).toMatchObject({ ignored: false });
  expect((await api.filesFind(SID, "dist")).paths).toEqual([]);
});

// S-DT-4
test("filesList gives the folders first, then the files, by name ignoring case, with paths from the root", async () => {
  const api = new FakeApi();
  const root = await api.filesList(SID, "");
  expect(root.map(e => [e.name, e.kind])).toEqual([
    ["assets", "dir"],
    ["data", "dir"],
    ["dist", "dir"],
    ["docs", "dir"],
    ["node_modules", "dir"],
    ["src", "dir"],
    [".gitignore", "file"],
    ["package.json", "file"],
    ["README.md", "file"],
  ]);
  const queries = await api.filesList(SID, "src/queries");
  expect(queries).toEqual([
    { name: "orders.sql", path: "src/queries/orders.sql", kind: "file", ignored: false },
    { name: "report.sql", path: "src/queries/report.sql", kind: "file", ignored: false },
  ]);
  expect(await api.filesList(SID, "src")).toEqual([{ name: "queries", path: "src/queries", kind: "dir", ignored: false }]);
  expect(await api.filesList(SID, "src/")).toEqual(await api.filesList(SID, "src"));
  expect(api.calls.filter(c => c.name === "filesList").length).toBe(5);
});

// S-DT-4
test("filesList refuses a path that leaves the folder, a missing folder, a file, and a session without files", async () => {
  const api = new FakeApi();
  for (const escape of ["..", "../x", "src/../..", "C:\\Windows", "/etc"]) {
    await expect(api.filesList(SID, escape), escape).rejects.toThrow("Path must stay inside the worktree");
  }
  await expect(api.filesList(SID, "nope")).rejects.toThrow("not found: nope");
  await expect(api.filesList(SID, "README.md")).rejects.toThrow("README.md is not a folder");
  await expect(api.filesList("no-such-session", "")).rejects.toThrow();
  expect(await api.filesList("s-a1", "")).toEqual([]); // a session the seed gave no files: an empty folder
});

// S-DT-7
test("filesRead gives a text file whole, a binary or a big one as a refusal, and says its size", async () => {
  const api = new FakeApi();
  const text = await api.filesRead(SID, "src/queries/orders.sql");
  expect(text.path).toBe("src/queries/orders.sql");
  expect(text.body).toMatchObject({ type: "text" });
  expect(text.body.type === "text" && text.body.text).toContain("SELECT");
  expect(text.size).toBe(new TextEncoder().encode(text.body.type === "text" ? text.body.text : "").length);
  expect(await api.filesRead(SID, "assets/logo.png")).toEqual({ path: "assets/logo.png", size: 4096, body: { type: "binary" } });
  expect(await api.filesRead(SID, "data/dump.sql")).toEqual({ path: "data/dump.sql", size: 5242880, body: { type: "too_large" } });
});

// S-DT-7
test("filesRead refuses a path outside the folder, a folder, and a file that is not there", async () => {
  const api = new FakeApi();
  for (const escape of ["../x.txt", "src/../../x", "C:\\Windows\\win.ini", "/etc/passwd"]) {
    await expect(api.filesRead(SID, escape), escape).rejects.toThrow("Path must stay inside the worktree");
  }
  await expect(api.filesRead(SID, "src")).rejects.toThrow("src is not a file");
  await expect(api.filesRead(SID, "src/none.rs")).rejects.toThrow("not found: src/none.rs");
});

// S-DT-5
test("filesFind matches any part of a path ignoring case, in path order, and stops at 300", async () => {
  const api = new FakeApi();
  expect(await api.filesFind(SID, "SQL")).toEqual({ paths: ["data/dump.sql", "src/queries/orders.sql", "src/queries/report.sql"], truncated: false });
  expect(await api.filesFind(SID, "queries")).toEqual({ paths: ["src/queries/orders.sql", "src/queries/report.sql"], truncated: false });
  expect((await api.filesFind(SID, "chú")).paths).toEqual(["docs/ghi chú truy vấn.md"]);
  expect(await api.filesFind(SID, "  ")).toEqual({ paths: [], truncated: false });
  expect(await api.filesFind(SID, "zzz")).toEqual({ paths: [], truncated: false });
  for (let n = 0; n < 305; n++) api.seed.filesBySession[SID]![`many/file${String(n).padStart(4, "0")}.txt`] = "x";
  const many = await api.filesFind(SID, "file");
  expect(many.paths).toHaveLength(300);
  expect(many.truncated).toBe(true);
});

// S-DT-4
test("a failure the test asked for rejects the next call, like the core's would", async () => {
  const api = new FakeApi();
  api.failNext("filesList", "disk on fire");
  await expect(api.filesList(SID, "")).rejects.toThrow("disk on fire");
  expect((await api.filesList(SID, "")).length).toBeGreaterThan(0);
});
