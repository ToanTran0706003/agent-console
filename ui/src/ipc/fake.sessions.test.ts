import { expect, test, vi } from "vitest";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import { FakeApi } from "./fake";
import { defaultProjectWorkflow, defaultSeed, teamSeed } from "./seed";

test("create rejects a blank team lead without adding a session or emitting events", async () => {
  const api = new FakeApi();
  const before = structuredClone(api.sessions);
  const seen = vi.fn();
  api.on("session-changed", seen);
  api.on("transcript-appended", seen);
  await expect(api.sessionCreate({ project_id: "a", agent: "blank", mode: "terminal", team: true } as CreateSessionInput)).rejects.toThrow("a blank terminal cannot lead a team");
  expect(api.sessions).toEqual(before);
  expect(seen).not.toHaveBeenCalled();
  const session = await api.sessionCreate({ project_id: "a", agent: "claude", mode: "chat" } as CreateSessionInput);
  expect(session.id).toBe("new-s-1");
});

test("create passes the team flag through as a lead only", async () => {
  const api = new FakeApi();
  for (const team of [true, false, undefined]) {
    const session = await api.sessionCreate({ project_id: "a", agent: "claude", mode: "chat", team } as CreateSessionInput);
    expect(session).toMatchObject({ team: team ? { role: "lead" } : null });
    expect(await api.sessionsList()).toContainEqual(session);
  }
});

test("FakeApi create → list → delete round trip and failNext", async () => {
  const api = new FakeApi(defaultSeed());
  const before = (await api.sessionsList()).length;
  const s = await api.sessionCreate({ project_id: "a", agent: "claude", mode: "chat" } as CreateSessionInput);
  expect((await api.sessionsList()).length).toBe(before + 1);
  expect(s.state).toBe("starting");
  api.failNext("sessionCreate", "branch already exists");
  await expect(api.sessionCreate({ project_id: "a" } as CreateSessionInput)).rejects.toThrow("branch already exists");
  expect(await api.sessionDelete(s.id, true)).toBe(false);
  expect(await api.sessionsList()).toHaveLength(before);
});

test("fake_create_in_an_existing_worktree_shares_it", async () => {
  const api = new FakeApi();
  const initial: CreateSessionInput = {
    project_id: "a", repo_id: "a-mobile", agent: "claude", mode: "chat", host_id: null,
    name: null, base_ref: null, branch: null, account_id: null, parent_id: null, note: null,
  };
  const first = await api.sessionCreate(initial);
  const input: CreateSessionInput = { ...initial, repo_id: null, agent: "codex", worktree_id: first.worktree!.id };
  const joining = await api.sessionCreate(input);
  expect(joining.id).not.toBe(first.id);
  expect(joining.cwd).toBe(first.cwd);
  expect(joining.worktree).toEqual(first.worktree);
  for (const mismatch of [{ project_id: "b" }, { repo_id: "a-api" }, { host_id: "wsl:Ubuntu" }]) {
    await expect(api.sessionCreate({ ...input, ...mismatch })).rejects.toThrow("worktree of another project/repo/host");
  }
  const preview = await api.cleanupPreview();
  expect(preview.kept).toEqual(expect.arrayContaining([first.id, joining.id].map(session_id =>
    expect.objectContaining({ session_id, cause: "shared_worktree" }),
  )));
  expect(await api.sessionDelete(first.id, true)).toBe(false);
  expect((await api.sessionsList()).find(s => s.id === joining.id)?.worktree).toEqual(first.worktree);
  expect(await api.sessionDelete(joining.id, true)).toBe(false);
  expect((await api.sessionsList()).some(s => s.id === joining.id)).toBe(false);
});

test("FakeApi refuses to join a team worker's worktree", async () => {
  const api = new FakeApi(teamSeed());
  const worker = api.sessions.find(s => s.id === "team-w1")!;
  const count = api.sessions.length;
  const input = {
    project_id: worker.project_id, host_id: worker.host_id, worktree_id: worker.worktree!.id,
    agent: "codex", mode: "chat",
  } as CreateSessionInput;
  await expect(api.sessionCreate(input)).rejects.toThrow("team worker");
  expect(api.sessions).toHaveLength(count);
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
  expect(sessions.every(s => s.cwd !== "")).toBe(true);
  expect(sessions.filter(s => s.host_id === "wsl:Ubuntu").map(s => [s.id, s.state])).toEqual([["s-wait", "waiting_input"], ["s-ticket", "done"]]);
  expect(sessions.filter(s => !["s-wait", "s-ticket"].includes(s.id)).every(s => s.host_id === "local")).toBe(true);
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
  const { items } = await new FakeApi().sessionOpen("s-perm");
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
  api.seed.projects.push({ id: "f", name: "Notes", root_path: "C:\\notes", kind: "folder", color: "#475569", hidden: false, sort: 9, repos: [], config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null, workflow: defaultProjectWorkflow() } });
  const s = await api.sessionCreate({ project_id: "f", agent: "blank", mode: "terminal" } as CreateSessionInput);
  expect(s.worktree).toBeNull();
  expect(s.cwd).toBe("C:\\notes");
});

test("rootless worktree sessions use their worktree cwd and a rootless folder fails", async () => {
  const api = new FakeApi();
  const project = api.seed.projects[0]!;
  project.root_path = null;
  const original = api.sessions.find(session => session.id === "s-run")!;
  const input: CreateSessionInput = {
    project_id: project.id, agent: "claude", mode: "chat", repo_id: null, host_id: null,
    name: null, branch: null, base_ref: null, account_id: null, parent_id: null, note: null,
  };
  const joined = await api.sessionCreate({ ...input, worktree_id: original.worktree!.id });
  expect(joined.cwd).toBe(original.cwd);
  const created = await api.sessionCreate({ ...input, name: "Rootless" });
  expect(created.cwd).toBe(created.worktree!.path);

  const folder = api.seed.projects[1]!;
  folder.kind = "folder";
  folder.root_path = null;
  const count = api.sessions.length;
  await expect(api.sessionCreate({ ...input, project_id: folder.id })).rejects.toThrow("[local_project_root_missing]");
  expect(api.sessions).toHaveLength(count);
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

// S-SE-7
test("last_seen_seq records the max transcript sequence only on read or open", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-wait")!;
  await api.sessionMarkRead(session.id);
  expect(session).toMatchObject({ last_seen_seq: 19 });
  api.seed.transcripts[session.id]!.push({ seq: 25, at: "t", event: { type: "notice", text: "later" } });
  await api.sessionMarkUnread(session.id);
  expect(session).toMatchObject({ last_seen_seq: 19 });
  await api.sessionOpen(session.id);
  expect(session).toMatchObject({ last_seen_seq: 25 });
  api.seed.transcripts[session.id] = [];
  await api.sessionMarkRead(session.id);
  expect(session).toMatchObject({ last_seen_seq: null });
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
  await api.projectRemove("b", (await api.projectRemovePreview("b")).token);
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

// S-CW-10: the fake answers `sessionBranchPlan` as the core's `branch_plan` does
test("branch plan: a free name is free, a taken one offers the next free name, a checked-out branch says where", async () => {
  const api = new FakeApi();
  const plan = (input: Partial<CreateSessionInput>) => api.sessionBranchPlan({ project_id: "a", agent: "claude", mode: "chat", ...input } as CreateSessionInput);
  expect(await plan({ name: "Sửa tổng tiền" })).toEqual({ branch: "demo/sua-tong-tien", exists: false, checked_out_at: null, free_name: "demo/sua-tong-tien", local_branch: null });
  // s-a1 works on demo/sua-loi-don-hang in its worktree
  expect(await plan({ name: "Sửa lỗi đơn hàng" })).toEqual({
    branch: "demo/sua-loi-don-hang",
    exists: true,
    checked_out_at: "C:\\code\\project-a\\.worktrees\\api\\sua-loi-don-hang",
    free_name: "demo/sua-loi-don-hang-2",
    local_branch: null,
  });
  // the repo's own checkout has its default branch; feat/login exists and is checked out nowhere
  expect(await plan({ branch: "main" })).toMatchObject({ exists: true, checked_out_at: "C:\\code\\project-a\\api" });
  expect(await plan({ branch: "feat/login" })).toEqual({ branch: "feat/login", exists: true, checked_out_at: null, free_name: "feat/login-2", local_branch: null });
  // nothing to decide: no name and no branch, a name with no letters, a folder project
  expect(await plan({})).toBeNull();
  expect(await plan({ name: "🙂" })).toBeNull();
  api.seed.projects.push({ id: "f", name: "Notes", root_path: "C:\\notes", kind: "folder", color: "#475569", hidden: false, sort: 9, repos: [], config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null, workflow: defaultProjectWorkflow() } });
  expect(await plan({ project_id: "f", name: "notes" })).toBeNull();
  await expect(plan({ project_id: "nope", name: "x" })).rejects.toThrow("not found: project nope");
});

// S-CW-10
test("create: a name on the branch a deleted session left behind, and on the free name beside a taken one, both work", async () => {
  const api = new FakeApi();
  const first = await api.sessionCreate({ project_id: "a", name: "same", agent: "claude", mode: "chat" } as CreateSessionInput);
  expect(await api.sessionBranchPlan({ project_id: "a", name: "same" } as CreateSessionInput)).toMatchObject({ exists: true, checked_out_at: first.cwd, free_name: "demo/same-2" });
  await api.sessionDelete(first.id, false); // the branch stays, checked out nowhere
  const plan = (await api.sessionBranchPlan({ project_id: "a", name: "same" } as CreateSessionInput))!;
  expect(plan).toEqual({ branch: "demo/same", exists: true, checked_out_at: null, free_name: "demo/same-2", local_branch: null });
  const again = await api.sessionCreate({ project_id: "a", name: "same", branch: plan.branch } as CreateSessionInput);
  expect(again).toMatchObject({ title: "same", auto_named: false });
  expect(again.worktree?.branch).toBe("demo/same");
  expect(again.cwd.endsWith("\\.worktrees\\api\\same")).toBe(true); // the folder follows the name, not the branch
  const beside = await api.sessionCreate({ project_id: "a", name: "same", branch: "demo/same-2" } as CreateSessionInput);
  expect(beside.worktree?.branch).toBe("demo/same-2");
  expect((await api.sessionBranchPlan({ project_id: "a", name: "same" } as CreateSessionInput))?.free_name).toBe("demo/same-3");
});

// S-CW-10: the fake mirrors the core: `origin/<name>` with no local `<name>` works on the local branch `<name>`
test("create: a remote-only branch works on a local branch of the same name", async () => {
  const api = new FakeApi();
  const branches = await api.repoBranches("a-api");
  expect(branches).toContain("origin/feature");
  expect(branches).not.toContain("feature");
  const plan = (input: Partial<CreateSessionInput>) => api.sessionBranchPlan({ project_id: "a", agent: "claude", mode: "chat", ...input } as CreateSessionInput);
  expect(await plan({ branch: "origin/feature" })).toEqual({
    branch: "origin/feature",
    exists: true,
    checked_out_at: null,
    free_name: "feature-2",
    local_branch: "feature",
  });
  const s = await api.sessionCreate({ project_id: "a", branch: "origin/feature" } as CreateSessionInput);
  expect(s.worktree?.branch).toBe("feature");
  expect(s.cwd.endsWith("\\.worktrees\\api\\feature")).toBe(true); // named after the local branch, not nested under the remote
  // the local branch is now checked out in that worktree
  expect(await plan({ branch: "origin/feature" })).toMatchObject({ local_branch: "feature", checked_out_at: s.cwd });
});

// S-CW-10
test("create: a branch checked out elsewhere is refused with git's reason, and a taken new branch with git's other message", async () => {
  const api = new FakeApi();
  const count = api.sessions.length;
  await expect(api.sessionCreate({ project_id: "a", branch: "main" } as CreateSessionInput)).rejects.toThrow("'main' is already used by worktree at 'C:\\code\\project-a\\api'");
  await expect(api.sessionCreate({ project_id: "a", branch: "demo/sua-loi-don-hang" } as CreateSessionInput)).rejects.toThrow("already used by worktree at 'C:\\code\\project-a\\.worktrees\\api\\sua-loi-don-hang'");
  await expect(api.sessionCreate({ project_id: "a", name: "Sửa lỗi đơn hàng" } as CreateSessionInput)).rejects.toThrow("a branch named 'demo/sua-loi-don-hang' already exists");
  expect(api.sessions).toHaveLength(count);
});

// S-SB-7
test("delete: local-only files are refused until the same list is confirmed", async () => {
  const api = new FakeApi();
  expect(await api.sessionDeletePreview("s-a3")).toEqual({ local_files: { paths: [], total: 0, complete: true }, broken: false, uncommitted: [], uncommitted_total: 0 });
  const two = { paths: [".env", "local.db"], total: 2, complete: true };
  api.setDeletePreview("s-a3", { local_files: two });
  expect(await api.sessionDeletePreview("s-a3")).toEqual({ local_files: two, broken: false, uncommitted: [], uncommitted_total: 0 });
  await expect(api.sessionDelete("s-a3", false)).rejects.toThrow("[worktree_has_local_files]");
  await expect(api.sessionDelete("s-a3", false, { paths: [".env"], total: 1, complete: true })).rejects.toThrow("[worktree_has_local_files]");
  expect(api.sessions.some(s => s.id === "s-a3")).toBe(true);
  // a copy of the list the dialog showed
  expect(await api.sessionDelete("s-a3", false, structuredClone(two))).toBe(false);
  expect(api.sessions.some(s => s.id === "s-a3")).toBe(false);
  expect(api.calls.filter(c => c.name === "sessionDelete").map(c => c.args)).toEqual([
    ["s-a3", false],
    ["s-a3", false, { paths: [".env"], total: 1, complete: true }],
    ["s-a3", false, two],
  ]);
});

// S-SB-7
test("delete: a broken worktree's session goes and its branch stays", async () => {
  const api = new FakeApi();
  const branch = api.sessions.find(s => s.id === "s-a3")!.worktree!.branch;
  api.setDeletePreview("s-a3", { broken: true });
  expect(await api.sessionDeletePreview("s-a3")).toEqual({ local_files: { paths: [], total: 0, complete: true }, broken: true, uncommitted: [], uncommitted_total: 0 });
  expect(await api.sessionDelete("s-a3", true)).toBe(false);
  expect(api.sessions.some(s => s.id === "s-a3")).toBe(false);
  // the branch outlived the session: Create sees it as an existing branch checked out nowhere
  expect(await api.sessionBranchPlan({ project_id: "a", agent: "claude", mode: "chat", branch } as CreateSessionInput))
    .toMatchObject({ exists: true, checked_out_at: null });
});
