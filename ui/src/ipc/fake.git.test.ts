import { expect, test } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// `s-run` is the seed's session with changes: one staged, one modified and one untracked file.
const SEEDED = "s-run";

test("gitStatus of the seeded session has a staged, a modified and an untracked file", async () => {
  const s = await new FakeApi(defaultSeed()).gitStatus(SEEDED);
  expect(s.files).toHaveLength(3);
  expect(s.files.some(f => f.index === "?" && f.worktree === "?")).toBe(true);
  expect(s.files.filter(f => f.index !== "." && f.index !== "?")).toHaveLength(1); // staged
  expect(s.files.filter(f => f.worktree !== "." && f.worktree !== "?")).toHaveLength(1); // modified
  expect(s.branch).toBe("demo/toi-uu-truy-van");
});

test("gitStatus is a command: logged with the session id, rejects like any other, and hands out a copy", async () => {
  const api = new FakeApi();
  const first = await api.gitStatus(SEEDED);
  expect(api.calls.at(-1)).toEqual({ name: "gitStatus", args: [SEEDED] });
  first.files.length = 0; // the caller's copy: the fake's own state must not move
  expect((await api.gitStatus(SEEDED)).files).toHaveLength(3);
  api.failNext("gitStatus", "boom");
  await expect(api.gitStatus(SEEDED)).rejects.toThrow("boom");
  expect((await api.gitStatus(SEEDED)).files).toHaveLength(3);
});

test("a session with a worktree but nothing seeded is clean, on its own branch", async () => {
  const api = new FakeApi();
  expect(await api.gitStatus("s-wait")).toEqual({ branch: "demo/uat-95", upstream: null, ahead: 0, behind: 0, files: [] });
});

test("a session without a worktree, or an unknown one, is refused like the core does", async () => {
  const api = new FakeApi();
  const folderSession = api.sessions.find(s => s.id === "s-exit")!;
  folderSession.worktree = null;
  await expect(api.gitStatus("s-exit")).rejects.toThrow("This session has no worktree");
  await expect(api.gitStatus("nope")).rejects.toThrow("not found: session nope");
});
