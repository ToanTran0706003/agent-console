import { expect, test, vi } from "vitest";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

test("FakeApi create → list → delete round trip and failNext", async () => {
  const api = new FakeApi(defaultSeed());
  const before = (await api.sessionsList()).length;
  const s = await api.sessionCreate({ project_id: "a", agent: "claude", mode: "chat" } as CreateSessionInput);
  expect((await api.sessionsList()).length).toBe(before + 1);
  expect(s.state).toBe("starting");
  api.failNext("sessionCreate", "branch already exists");
  await expect(api.sessionCreate({ project_id: "a" } as CreateSessionInput)).rejects.toThrow("branch already exists");
  expect(await api.sessionDelete(s.id, true)).toBe(true);
});

// The seed ids and states below are what later milestones' tests rely on (M2-T05).
test("seed sessions: the fixed ids, projects and states, and one session in every state", () => {
  const { sessions } = new FakeApi().seed;
  const by = Object.fromEntries(sessions.map(s => [s.id, s]));
  expect(by["s-a1"]).toMatchObject({ project_id: "a", state: "waiting_input", pinned: true, mode: "chat", agent: "claude" });
  expect(by["s-a3"]).toMatchObject({ project_id: "a", state: "done", parent_id: "s-a1" });
  expect(by["s-a2"]).toMatchObject({ project_id: "a", state: "error", parent_id: "s-a1" });
  expect(by["s-run"]).toMatchObject({ project_id: "a", state: "working", mode: "chat", agent: "claude" });
  expect(by["s-wait"]).toMatchObject({ project_id: "b", state: "waiting_input", unread: true, note: "check totals" });
  expect(by["s-perm"]).toMatchObject({ project_id: "b", state: "needs_permission", mode: "chat", agent: "claude" });
  expect(by["s-sleep"]).toMatchObject({ project_id: "c", state: "sleeping", mode: "terminal", agent: "codex" });
  expect(new Set(sessions.map(s => s.state))).toEqual(
    new Set(["starting", "working", "needs_permission", "waiting_input", "error", "done", "sleeping", "exited"]),
  );
  expect(sessions.filter(s => s.parent_id === "s-a1").map(s => s.id).sort()).toEqual(["s-a2", "s-a3"]);
  expect(sessions.filter(s => s.pinned)).toHaveLength(1);
  expect(sessions.every(s => s.cwd !== "" && s.host_id === "local")).toBe(true);
});

test("seed paths: project roots, repo folders, and each worktree under <repo parent>\\.worktrees\\<repo name>\\<slug>", () => {
  const { projects, sessions } = new FakeApi().seed;
  expect(projects.map(p => p.root_path)).toEqual(["C:\\code\\project-a", "C:\\code\\project-b", "C:\\code\\project-c"]);
  expect(projects[0]?.repos.map(r => r.path)).toEqual(["C:\\code\\project-a\\api", "C:\\code\\project-a\\mobile"]);
  const by = Object.fromEntries(sessions.map(s => [s.id, s]));
  expect(by["s-a1"]?.cwd).toBe("C:\\code\\project-a\\.worktrees\\api\\sua-loi-don-hang");
  expect(by["s-run"]?.cwd).toBe("C:\\code\\project-a\\.worktrees\\mobile\\toi-uu-truy-van");
  expect(by["s-wait"]?.cwd).toBe("C:\\code\\.worktrees\\project-b\\uat-95");
  expect(by["s-wait"]?.worktree).toMatchObject({ path: by["s-wait"]?.cwd, branch: "demo/uat-95", base_ref: "main" });
});

test("s-perm's transcript ends with the pending permission req-1", async () => {
  const items = await new FakeApi().sessionOpen("s-perm");
  expect(items.at(-1)?.event).toMatchObject({ type: "permission_requested", request_id: "req-1", tool: "Bash", input: { command: "git push" } });
});

test("sessions is a live view of the seed", () => {
  const api = new FakeApi();
  expect(api.sessions).toBe(api.seed.sessions);
});

test("create: a creature name, a branch off the project's prefix, a worktree path, and the session announced", async () => {
  const api = new FakeApi();
  const seen = vi.fn();
  api.on("session-changed", seen);
  const s = await api.sessionCreate({ project_id: "b", agent: "codex", mode: "terminal", note: "n1", parent_id: "s-wait" } as CreateSessionInput);
  expect(s).toMatchObject({ project_id: "b", state: "starting", auto_named: true, agent: "codex", mode: "terminal", note: "n1", parent_id: "s-wait", unread: false, pinned: false });
  expect(s.title).toBe(s.creature);
  expect(s.worktree).toMatchObject({ repo_id: "b-main", base_ref: "main", branch: expect.stringMatching(new RegExp(`/${s.creature}$`)) });
  expect(s.cwd).toBe(s.worktree?.path);
  expect(s.cwd).toBe(`C:\\code\\.worktrees\\project-b\\${s.creature}`);
  expect(seen).toHaveBeenCalledWith(s);
  const second = await api.sessionCreate({ project_id: "b" } as CreateSessionInput);
  expect(second.creature).not.toBe(s.creature);
  expect(second.cwd).not.toBe(s.cwd);
});

test("create: name becomes an ASCII slug, base_ref and repo_id are kept, an existing branch is checked out", async () => {
  const api = new FakeApi();
  const named = await api.sessionCreate({ project_id: "a", repo_id: "a-mobile", name: "Sửa tổng tiền", base_ref: "develop" } as CreateSessionInput);
  expect(named).toMatchObject({ title: "Sửa tổng tiền", auto_named: false });
  expect(named.worktree).toMatchObject({ repo_id: "a-mobile", base_ref: "develop" });
  expect(named.worktree?.branch.endsWith("/sua-tong-tien")).toBe(true);
  const checkedOut = await api.sessionCreate({ project_id: "a", branch: "feat/x" } as CreateSessionInput);
  expect(checkedOut.worktree?.branch).toBe("feat/x");
  expect(checkedOut.auto_named).toBe(false);
});

test("create: the same name twice is refused with git's message, nothing is added; unknown project rejects", async () => {
  const api = new FakeApi();
  await api.sessionCreate({ project_id: "a", name: "same" } as CreateSessionInput);
  const count = api.sessions.length;
  await expect(api.sessionCreate({ project_id: "a", name: "same" } as CreateSessionInput)).rejects.toThrow("already exists");
  expect(api.sessions).toHaveLength(count);
  await expect(api.sessionCreate({ project_id: "nope" } as CreateSessionInput)).rejects.toThrow("not found: project nope");
});

test("create in a folder project: no worktree, cwd is the project root", async () => {
  const api = new FakeApi();
  api.seed.projects.push({ id: "f", name: "Notes", root_path: "C:\\notes", kind: "folder", color: "#475569", hidden: false, sort: 9, repos: [], config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null } });
  const s = await api.sessionCreate({ project_id: "f", agent: "blank", mode: "terminal" } as CreateSessionInput);
  expect(s.worktree).toBeNull();
  expect(s.cwd).toBe("C:\\notes");
});

test("update patches the fields, a title clears auto_named, and the change is announced", async () => {
  const api = new FakeApi();
  const seen = vi.fn();
  api.on("session-changed", seen);
  const u = await api.sessionUpdate("s-start", { title: "T", note: "N", pinned: true, work_status: "in_review" });
  expect(u).toMatchObject({ title: "T", note: "N", pinned: true, work_status: "in_review", auto_named: false });
  expect(seen).toHaveBeenCalledWith(u);
  await expect(api.sessionUpdate("nope", { pinned: true })).rejects.toThrow("not found: session nope");
});

test("open returns the transcript and marks the session read; mark unread and focus are recorded", async () => {
  const api = new FakeApi();
  expect(api.sessions.find(s => s.id === "s-wait")?.unread).toBe(true);
  const seen = vi.fn();
  api.on("session-changed", seen);
  await api.sessionOpen("s-wait");
  expect(api.sessions.find(s => s.id === "s-wait")?.unread).toBe(false);
  expect(seen).toHaveBeenCalledWith(expect.objectContaining({ id: "s-wait", unread: false }));
  await api.sessionMarkUnread("s-wait");
  expect(api.sessions.find(s => s.id === "s-wait")?.unread).toBe(true);
  await api.sessionMarkRead("s-wait");
  expect(api.sessions.find(s => s.id === "s-wait")?.unread).toBe(false);
  await api.sessionFocus(null);
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: [null] });
  await expect(api.sessionOpen("nope")).rejects.toThrow("not found: session nope");
});

test("delete announces the removal, reports the branch, and orphans the children", async () => {
  const api = new FakeApi();
  const gone = vi.fn();
  api.on("session-removed", gone);
  expect(await api.sessionDelete("s-a1", false)).toBe(false);
  expect(gone).toHaveBeenCalledWith({ id: "s-a1" });
  expect(api.sessions.find(s => s.id === "s-a1")).toBeUndefined();
  expect(api.sessions.find(s => s.id === "s-a2")?.parent_id).toBeNull();
  await expect(api.sessionDelete("s-a1", false)).rejects.toThrow("not found: session s-a1");
});

test("repoBranches lists the default branch first, then develop and others; an unknown repo rejects", async () => {
  const api = new FakeApi();
  const branches = await api.repoBranches("a-api");
  expect(branches[0]).toBe("main");
  expect(branches).toContain("develop");
  expect(new Set(branches).size).toBe(branches.length);
  await expect(api.repoBranches("nope")).rejects.toThrow("not found: repository nope");
});

test("removing a project drops its sessions, as the core's foreign keys do, without a session-removed event", async () => {
  const api = new FakeApi();
  const gone = vi.fn();
  api.on("session-removed", gone);
  await api.projectRemove("b");
  expect(api.sessions.some(s => s.project_id === "b")).toBe(false);
  expect(api.sessions.some(s => s.project_id === "a")).toBe(true);
  expect(gone).not.toHaveBeenCalled();
});

test("failNext fails only the next call of that method, still logs it, and leaves other methods alone", async () => {
  const api = new FakeApi();
  api.failNext("sessionOpen", "boom");
  await expect(api.sessionsList()).resolves.toBeDefined();
  await expect(api.sessionOpen("s-run")).rejects.toThrow("boom");
  expect(api.calls.at(-1)).toEqual({ name: "sessionOpen", args: ["s-run"] });
  await expect(api.sessionOpen("s-run")).resolves.toBeDefined();
});
