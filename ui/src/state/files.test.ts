// What the Files tab knows of a session's folder: the folders it has loaded and which are open (S-DT-4).
import { beforeEach, expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useFiles } from "./files";

const SID = "s-run";
let api: FakeApi;
beforeEach(() => {
  api = new FakeApi();
  useFiles.getState().reset();
});
const entry = (id = SID) => useFiles.getState().bySession[id];
const lists = () => api.calls.filter(c => c.name === "filesList").map(c => c.args[1]);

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
  expect(entry()!.error).toBe("Access is denied");
  expect(entry()!.open.has("src")).toBe(false);
  expect(entry()!.dirs[""]).toBeDefined();
  api.failNext("filesList", "disk gone");
  await refresh(api, SID);
  expect(entry()!.error).toBe("disk gone");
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
  expect(entry()!.error).toContain("access denied");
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
