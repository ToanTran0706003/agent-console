// What the Files tab knows of a session's folder: the folders it has loaded and which are open (S-DT-4).
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { FileEntry } from "../bindings/FileEntry";
import { FakeApi } from "../ipc/fake";
import { useFiles, watchFiles } from "./files";

const SID = "s-run";
let api: FakeApi;
beforeEach(() => {
  api = new FakeApi();
  useFiles.getState().reset();
});
afterEach(() => {
  useFiles.getState().reset();
  vi.useRealTimers();
});
const entry = (id = SID) => useFiles.getState().bySession[id];
const lists = () => api.calls.filter(c => c.name === "filesList").map(c => c.args[1]);

test("visible explorers share reads, keep malformed and timed-out snapshots, and drop old replies", async () => {
  vi.useFakeTimers();
  const first = watchFiles(api, SID);
  const second = watchFiles(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  expect(lists()).toEqual([""]);
  const snapshot = entry()!.dirs;
  const reads = vi.spyOn(api, "filesList").mockResolvedValueOnce(null as unknown as FileEntry[]);
  await vi.advanceTimersByTimeAsync(2000);
  expect(entry()).toMatchObject({ dirs: snapshot, error: { code: "invalid" }, refreshing: false });
  let late!: (files: FileEntry[]) => void;
  reads.mockReturnValueOnce(new Promise(resolve => { late = resolve; }));
  await vi.advanceTimersByTimeAsync(2000);
  const count = reads.mock.calls.length;
  await vi.advanceTimersByTimeAsync(4999);
  expect(reads).toHaveBeenCalledTimes(count);
  await vi.advanceTimersByTimeAsync(1);
  expect(entry()).toMatchObject({ dirs: snapshot, error: { code: "timeout" }, refreshing: false });
  await useFiles.getState().refresh(api, SID);
  const fresh = entry()!.dirs;
  late([{ name: "late.txt", path: "late.txt", kind: "file", ignored: false }]);
  await vi.advanceTimersByTimeAsync(0);
  expect(entry()!.dirs).toEqual(fresh);
  reads.mockReturnValueOnce(new Promise(resolve => { late = resolve; }));
  await vi.advanceTimersByTimeAsync(1000);
  first();
  second();
  const reopen = watchFiles(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  late([{ name: "old-owner.txt", path: "old-owner.txt", kind: "file", ignored: false }]);
  await vi.advanceTimersByTimeAsync(0);
  expect(entry()!.dirs[""]!.some(file => file.name === "old-owner.txt")).toBe(false);
  reopen();
});

test("hidden windows stop folder reads and discard a reply from before hiding", async () => {
  vi.useFakeTimers();
  const stop = watchFiles(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  let late!: (files: FileEntry[]) => void;
  const reads = vi.spyOn(api, "filesList").mockReturnValueOnce(new Promise(resolve => { late = resolve; }));
  await vi.advanceTimersByTimeAsync(2000);
  api.emit("window-visible", false);
  late([{ name: "hidden.txt", path: "hidden.txt", kind: "file", ignored: false }]);
  await vi.advanceTimersByTimeAsync(6000);
  expect(reads).toHaveBeenCalledTimes(1);
  expect(entry()!.dirs[""]!.some(file => file.name === "hidden.txt")).toBe(false);
  api.emit("window-visible", true);
  await vi.advanceTimersByTimeAsync(0);
  expect(reads).toHaveBeenCalledTimes(2);
  stop();
});

test("automatic folder polling does not stack uncancellable reads after the deadline", async () => {
  vi.useFakeTimers();
  const reads = vi.spyOn(api, "filesList").mockReturnValue(new Promise(() => {}));
  const stop = watchFiles(api, SID);
  await vi.advanceTimersByTimeAsync(12000);
  expect(entry()).toMatchObject({ refreshing: false, error: { code: "timeout" } });
  expect(reads).toHaveBeenCalledTimes(1);
  stop();
});

// S-DT-4
test("refresh loads the root of the folder, and says nothing is wrong", async () => {
  await useFiles.getState().refresh(api, SID);
  expect(entry()!.dirs[""]!.map(e => e.name)).toEqual(["assets", "data", "dist", "docs", "node_modules", "src", ".gitignore", "package.json", "README.md"]);
  expect(entry()!.error).toBeNull();
  expect(lists()).toEqual([""]);
});

// S-DT-4
test("a folder loads when it is opened, once; closing and opening it again does not ask again", async () => {
  const { toggle } = useFiles.getState();
  await toggle(api, SID, "src");
  expect(entry()!.open.has("src")).toBe(true);
  expect(entry()!.dirs.src!.map(e => e.path)).toEqual(["src/queries", "src/index.ts"]);
  expect(lists()).toEqual(["src"]);
  await toggle(api, SID, "src");
  expect(entry()!.open.has("src")).toBe(false);
  await toggle(api, SID, "src");
  expect(entry()!.open.has("src")).toBe(true);
  expect(lists()).toEqual(["src"]);
});

// S-DT-4
test("refresh asks again for the root and for every folder loaded, open or not", async () => {
  const { toggle, refresh } = useFiles.getState();
  await refresh(api, SID);
  await toggle(api, SID, "src");
  await toggle(api, SID, "src/queries");
  await toggle(api, SID, "src"); // closed, still loaded
  api.calls.length = 0;
  api.seed.filesBySession[SID]!["src/queries/new.sql"] = "select 2";
  await refresh(api, SID);
  expect([...lists()].sort()).toEqual(["", "src", "src/queries"]);
  expect(entry()!.dirs["src/queries"]!.map(e => e.name)).toEqual(["new.sql", "orders.sql", "report.sql"]);
});

// S-DT-4
test("a folder that is gone when refreshed is forgotten, quietly", async () => {
  const { toggle, refresh } = useFiles.getState();
  await refresh(api, SID);
  await toggle(api, SID, "docs");
  delete api.seed.filesBySession[SID]!["docs/ghi chú truy vấn.md"];
  await refresh(api, SID);
  expect(entry()!.dirs.docs).toBeUndefined();
  expect(entry()!.open.has("docs")).toBe(false);
  expect(entry()!.dirs[""]!.some(e => e.name === "docs")).toBe(false);
  expect(entry()!.error).toBeNull();
});

// S-DT-4
test("a failing read keeps what was shown and tells the reason; a folder that cannot open stays shut", async () => {
  const { toggle, refresh } = useFiles.getState();
  await refresh(api, SID);
  api.failNext("filesList", "Access is denied");
  await toggle(api, SID, "src");
  expect(entry()!.error?.detail).toBe("Access is denied");
  expect(entry()!.open.has("src")).toBe(false);
  expect(entry()!.dirs[""]).toBeDefined();
  api.failNext("filesList", "disk gone");
  await refresh(api, SID);
  expect(entry()!.error?.detail).toBe("disk gone");
  expect(entry()!.dirs[""]).toBeDefined();
  await refresh(api, SID);
  expect(entry()!.error).toBeNull();
});

// S-DT-4
test("each session has its own folders and its own open ones, and reset forgets them", async () => {
  const { toggle, refresh, reset } = useFiles.getState();
  await refresh(api, SID);
  await toggle(api, SID, "src");
  await refresh(api, "s-a1");
  expect(entry("s-a1")!.dirs[""]).toEqual([]);
  expect(entry("s-a1")!.open.size).toBe(0);
  expect(entry()!.open.has("src")).toBe(true);
  reset();
  expect(useFiles.getState().bySession).toEqual({});
});

// S-DT-10
test("opening a folder whose only entry is a folder opens that one too, down the chain, so the merged row shows the deepest folder's entries", async () => {
  const { toggle } = useFiles.getState();
  api.seed.filesBySession[SID]!["web/app/ui/Button.tsx"] = "x";
  api.seed.filesBySession[SID]!["web/app/ui/Input.tsx"] = "x";
  await toggle(api, SID, "web");
  expect([...entry()!.open].sort()).toEqual(["web", "web/app", "web/app/ui"]);
  expect(lists()).toEqual(["web", "web/app", "web/app/ui"]);
  // shutting the row shuts the deepest folder only, and opening it again asks for nothing
  await toggle(api, SID, "web/app/ui");
  expect([...entry()!.open].sort()).toEqual(["web", "web/app"]);
  await toggle(api, SID, "web/app/ui");
  expect([...entry()!.open].sort()).toEqual(["web", "web/app", "web/app/ui"]);
  expect(lists()).toEqual(["web", "web/app", "web/app/ui"]);
});

// S-DT-10
test("a folder with two entries, or one file, opens alone; an unreadable folder at the end of a chain is the entry's error and stays shut", async () => {
  const { toggle } = useFiles.getState();
  await toggle(api, SID, "src"); // queries and index.ts
  await toggle(api, SID, "docs"); // one file
  expect([...entry()!.open].sort()).toEqual(["docs", "src"]);
  api.seed.filesBySession[SID]!["web/app/ui/Button.tsx"] = "x";
  const real = api.filesList.bind(api);
  api.filesList = async (id, dir) => {
    if (dir === "web/app") throw new Error("access denied");
    return real(id, dir);
  };
  await toggle(api, SID, "web");
  expect(entry()!.open.has("web")).toBe(true);
  expect(entry()!.open.has("web/app")).toBe(false);
  expect(entry()!.error?.detail).toContain("access denied");
  expect(entry()!.failedDir).toBe("web/app");
});

// S-DT-10
test("collapseAll shuts every open folder at once, and keeps what was read", async () => {
  const { toggle, collapseAll } = useFiles.getState();
  await toggle(api, SID, "src");
  await toggle(api, SID, "src/queries");
  await toggle(api, SID, "docs");
  const read = Object.keys(entry()!.dirs).sort();
  collapseAll(SID);
  expect(entry()!.open.size).toBe(0);
  expect(Object.keys(entry()!.dirs).sort()).toEqual(read);
  expect(lists()).toEqual(["src", "src/queries", "docs"]);
  collapseAll("never-asked"); // a session the tab never read: nothing to shut, nothing broken
  expect(entry("never-asked")?.open.size ?? 0).toBe(0);
});

/** A chain `depth` folders deep, each holding only the next, with a file at the bottom: d0/d1/…/d{depth-1}/end.txt. */
function chain(depth: number) {
  const parts = Array.from({ length: depth }, (_, i) => `d${i}`);
  api.seed.filesBySession[SID]![`${parts.join("/")}/end.txt`] = "x";
  return parts.map((_, i) => parts.slice(0, i + 1).join("/"));
}

/** `filesList` that answers `held` only when the test lets it. */
function hold(held: string) {
  const real = api.filesList.bind(api);
  let release!: () => void;
  const gate = new Promise<void>(resolve => (release = resolve));
  waiting.on = false;
  api.filesList = async (id, dir) => {
    if (dir === held) {
      waiting.on = true;
      await gate;
    }
    return real(id, dir);
  };
  return release;
}
const waiting = { on: false };

// S-DT-10
test("the chain of single-folder folders that opens by itself stops at 32 levels, and goes on from there when that row is opened", async () => {
  const { toggle } = useFiles.getState();
  const folders = chain(40);
  await toggle(api, SID, folders[0]!);
  expect(entry()!.open.size).toBe(32);
  expect(lists()).toEqual(folders.slice(0, 32));
  expect(entry()!.open.has(folders[31]!)).toBe(true);
  expect(entry()!.open.has(folders[32]!)).toBe(false);
  await toggle(api, SID, folders[31]!); // the row that shows is the 32nd folder: shut it, and open it again
  await toggle(api, SID, folders[31]!);
  expect(entry()!.open.has(folders[32]!)).toBe(true); // 32 more levels from there
  expect(entry()!.open.size).toBe(32 + 8);
});

// S-DT-10
test("the chain stops when the folder it started from is shut while a folder of it is being read", async () => {
  const { toggle } = useFiles.getState();
  const folders = chain(6);
  const release = hold(folders[2]!);
  const opening = toggle(api, SID, folders[0]!);
  await vi.waitFor(() => expect(waiting.on).toBe(true));
  await toggle(api, SID, folders[0]!); // shut it
  expect(entry()!.open.has(folders[0]!)).toBe(false);
  release();
  await opening;
  expect(lists()).toEqual(folders.slice(0, 3)); // the one on its way was kept as read, and nothing after it was asked
  expect(entry()!.dirs[folders[2]!]).toBeDefined();
  expect(entry()!.open.has(folders[3]!)).toBe(false);
});

// S-DT-10
test("the chain stops when the folder being read is shut by the user meanwhile (the row that shows is the deepest one)", async () => {
  const { toggle } = useFiles.getState();
  const folders = chain(6);
  const release = hold(folders[2]!);
  const opening = toggle(api, SID, folders[0]!);
  await vi.waitFor(() => expect(waiting.on).toBe(true));
  await toggle(api, SID, folders[2]!); // the merged row shows folders[2], still on its way: the user shuts it
  release();
  await opening;
  expect(lists()).toEqual(folders.slice(0, 3));
  expect(entry()!.open.has(folders[3]!)).toBe(false);
});

// S-DT-10
test("the chain stops when the store is reset (the session or the app state changed) and leaves nothing behind", async () => {
  const { toggle, reset } = useFiles.getState();
  const folders = chain(6);
  const release = hold(folders[2]!);
  const opening = toggle(api, SID, folders[0]!);
  await vi.waitFor(() => expect(waiting.on).toBe(true));
  reset();
  release();
  await opening;
  expect(lists()).toEqual(folders.slice(0, 3));
  expect(entry()).toBeUndefined();
  expect(useFiles.getState().bySession).toEqual({});
});

// S-DT-4
test("a folder that was being read when the store was reset does not come back", async () => {
  const { toggle, reset } = useFiles.getState();
  const release = hold("docs");
  const opening = toggle(api, SID, "docs");
  await vi.waitFor(() => expect(waiting.on).toBe(true));
  reset();
  release();
  await opening;
  expect(entry()).toBeUndefined();
});
