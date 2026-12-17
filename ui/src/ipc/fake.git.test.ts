import { expect, test } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";

// `s-run` is the seed's session with changes: one staged, one modified and one untracked file.
const SEEDED = "s-run";

// S-VM-10: both branch readers follow the backend's remote-context prerequisites.
test("remote branch readers require an enabled host, work root and repository mapping", async () => {
  const api = new FakeApi();
  const project = api.seed.projects.find(p => p.repos.length > 0)!;
  const repo = project.repos[0]!;
  const host = await api.hostsAddSsh("fixture");
  const input: CreateSessionInput = {
    project_id: project.id, repo_id: repo.id, host_id: host.id, name: "fixture",
    base_ref: null, branch: null, agent: "claude", mode: "terminal",
    account_id: null, parent_id: null, note: null,
  };
  const refused = async () => {
    await expect(api.repoBranches(repo.id, host.id)).rejects.toThrow();
    await expect(api.sessionBranchPlan(input)).rejects.toThrow();
  };
  await refused();
  await api.hostSetRepoPath(host.id, repo.id, "/srv/repo");
  await refused();
  await api.hostUpdate(host.id, { work_root: "/srv/work", enabled: false });
  await refused();
  await api.hostUpdate(host.id, { enabled: true });
  await expect(api.repoBranches(repo.id, host.id)).resolves.toEqual(expect.any(Array));
  await expect(api.sessionBranchPlan(input)).resolves.toMatchObject({ exists: false });
  await api.hostSetRepoPath(host.id, repo.id, null);
  await refused();
  await expect(api.repoBranches(repo.id)).resolves.toEqual(expect.any(Array));
  await expect(api.sessionBranchPlan({ ...input, host_id: "local" })).resolves.toMatchObject({ exists: false });
});

test("project removal cascades repository host mappings without removing other projects' mappings", async () => {
  const api = new FakeApi();
  const projects = api.seed.projects.filter(p => p.repos.length > 0);
  const project = projects[0]!;
  const other = projects[1]!;
  const host = await api.hostsAddSsh("fixture");
  for (const p of [project, other]) {
    for (const repo of p.repos) await api.hostSetRepoPath(host.id, repo.id, "/srv/" + repo.id);
  }
  await api.projectRemove(project.id, (await api.projectRemovePreview(project.id)).token);
  for (const repo of project.repos) expect(await api.hostRepoPath(host.id, repo.id)).toBeNull();
  for (const repo of other.repos) expect(await api.hostRepoPath(host.id, repo.id)).toBe("/srv/" + repo.id);
});

// S-SE-12
test("commit message suggestions use staged filenames and keep the worktree untouched", async () => {
  const api = new FakeApi();
  api.seed.settings.source_control = structuredClone(api.seed.settings.source_control);
  api.seed.settings.source_control.recipes.commit_message.agent = "claude";
  const before = await api.gitStatus(SEEDED);
  expect(await api.commitMessageSuggest(SEEDED)).toContain("src/queries/orders.sql");
  expect(api.calls.at(-1)).toEqual({ name: "commitMessageSuggest", args: [SEEDED] });
  expect(await api.gitStatus(SEEDED)).toEqual(before);
  api.seed.settings.source_control.recipes.commit_message.agent = "codex";
  await expect(api.commitMessageSuggest(SEEDED)).rejects.toThrow(/^\[codex_recipe_unsupported\].*not supported/);
  api.seed.settings.source_control.ai_enabled = false;
  await expect(api.commitMessageSuggest(SEEDED)).rejects.toThrow("[source_control_ai_disabled] Source control AI actions are disabled");
});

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
  expect(await api.gitStatus("s-wait")).toEqual({
    branch: "demo/uat-95", upstream: null, ahead: 0, behind: 0, files: [],
    review: { branch_ref: "refs/heads/demo/uat-95", head: "fake-base", tree: "[]" },
  });
});

test("a session without a worktree, or an unknown one, is refused like the core does", async () => {
  const api = new FakeApi();
  const folderSession = api.sessions.find(s => s.id === "s-exit")!;
  folderSession.worktree = null;
  await expect(api.gitStatus("s-exit")).rejects.toThrow("This session has no worktree");
  await expect(api.gitStatus("nope")).rejects.toThrow("not found: session nope");
});

// ---- M6-T02: diff, stage, unstage, discard, commit ----
const letters = (s: { files: { path: string; index: string; worktree: string }[] }, path: string) => {
  const f = s.files.find(x => x.path === path);
  return f ? [f.index, f.worktree] : null;
};

test("gitDiff gives a unified diff per side: staged and unstaged differ, an untracked file is all additions", async () => {
  const api = new FakeApi();
  const staged = await api.gitDiff(SEEDED, "src/queries/orders.sql", true);
  const unstaged = await api.gitDiff(SEEDED, "src/queries/report.sql", false);
  const untracked = await api.gitDiff(SEEDED, "docs/ghi chú truy vấn.md", false);
  expect(staged).toContain("diff --git a/src/queries/orders.sql b/src/queries/orders.sql");
  expect(staged).toContain("@@ -1,3 +1,4 @@");
  expect(staged).toContain("(staged)");
  expect(unstaged).toContain("--- a/src/queries/report.sql");
  expect(unstaged).not.toContain("(staged)");
  expect(untracked).toContain("--- /dev/null");
  expect(untracked.split("\n").filter(l => l.startsWith("+") && !l.startsWith("+++"))).toHaveLength(3);
  expect(api.calls.at(-1)).toEqual({ name: "gitDiff", args: [SEEDED, "docs/ghi chú truy vấn.md", false] });
});

test("gitDiff is empty where git prints nothing: the other side of a file, or a file that is not changed", async () => {
  const api = new FakeApi();
  expect(await api.gitDiff(SEEDED, "src/queries/orders.sql", false)).toBe(""); // only staged
  expect(await api.gitDiff(SEEDED, "src/queries/report.sql", true)).toBe(""); // only modified
  expect(await api.gitDiff(SEEDED, "nothing.txt", false)).toBe("");
});

test("gitStage moves the worktree letter into the index; an untracked file becomes added", async () => {
  const api = new FakeApi();
  const s = await api.gitStage(SEEDED, ["src/queries/report.sql", "docs/ghi chú truy vấn.md"]);
  expect(letters(s, "src/queries/report.sql")).toEqual(["M", "."]);
  expect(letters(s, "docs/ghi chú truy vấn.md")).toEqual(["A", "."]);
  expect(letters(s, "src/queries/orders.sql")).toEqual(["M", "."]);
  expect(api.calls.at(-1)).toEqual({ name: "gitStage", args: [SEEDED, ["src/queries/report.sql", "docs/ghi chú truy vấn.md"]] });
  expect(letters(await api.gitStatus(SEEDED), "src/queries/report.sql")).toEqual(["M", "."]); // it sticks
});

test("gitUnstage is the reverse: the index letter goes back to the worktree; an added file is untracked again", async () => {
  const api = new FakeApi();
  await api.gitStage(SEEDED, ["docs/ghi chú truy vấn.md"]);
  const s = await api.gitUnstage(SEEDED, ["src/queries/orders.sql", "docs/ghi chú truy vấn.md"]);
  expect(letters(s, "src/queries/orders.sql")).toEqual([".", "M"]);
  expect(letters(s, "docs/ghi chú truy vấn.md")).toEqual(["?", "?"]);
});

test("staging then unstaging a partly staged file keeps both halves", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SEEDED]!.files.push({ path: "a.txt", index: "M", worktree: "M", renamed_from: null });
  expect(letters(await api.gitStage(SEEDED, ["a.txt"]), "a.txt")).toEqual(["M", "."]);
  expect(letters(await api.gitUnstage(SEEDED, ["a.txt"]), "a.txt")).toEqual([".", "M"]);
});

test("gitDiscard drops an untracked or modified file; the staged half of a partly staged file stays", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SEEDED]!.files.push({ path: "a.txt", index: "M", worktree: "M", renamed_from: null });
  const s = await api.gitDiscard(SEEDED, ["src/queries/report.sql", "docs/ghi chú truy vấn.md", "a.txt"]);
  expect(s.files.map(f => f.path)).toEqual(["src/queries/orders.sql", "a.txt"]);
  expect(letters(s, "a.txt")).toEqual(["M", "."]);
});

test("gitCommit clears what was staged, keeps untracked files and the unstaged half, and moves ahead", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SEEDED]!.files.push({ path: "a.txt", index: "M", worktree: "M", renamed_from: null });
  const review = (await api.gitStatus(SEEDED)).review!;
  const result = await api.gitCommit(SEEDED, "feat: it's done", review);
  expect(result).toMatchObject({ matches_review: true, differing_paths: [] });
  expect(api.calls.at(-1)).toEqual({ name: "gitCommit", args: [SEEDED, "feat: it's done", review] });
  const s = await api.gitStatus(SEEDED);
  expect(s.files.map(f => [f.path, f.index, f.worktree])).toEqual([
    ["src/queries/report.sql", ".", "M"],
    ["docs/ghi chú truy vấn.md", "?", "?"],
    ["a.txt", ".", "M"],
  ]);
  expect(s.ahead).toBe(3);
  expect(s.review?.head).toBe(result.commit);
  await api.gitCommitUndo(SEEDED, result.commit, review);
  const undone = await api.gitStatus(SEEDED);
  expect(undone.review?.head).toBe(review.head);
  expect(letters(undone, "a.txt")).toEqual(["M", "M"]);
});

test("gitCommit refuses an empty message and a commit with nothing staged, as the core does", async () => {
  const api = new FakeApi();
  const review = (await api.gitStatus(SEEDED)).review!;
  await expect(api.gitCommit(SEEDED, "  \n", review)).rejects.toThrow("Commit message is empty");
  await api.gitCommit(SEEDED, "first", review);
  await expect(api.gitCommit(SEEDED, "second", review)).rejects.toThrow("commit_review_changed");
  const fresh = (await api.gitStatus(SEEDED)).review!;
  await expect(api.gitCommit(SEEDED, "second", fresh)).rejects.toThrow("nothing to commit");
  expect((await api.gitStatus(SEEDED)).files).toHaveLength(2); // nothing changed by the refusals
});

test("a path outside the worktree or one git does not know is refused before anything changes", async () => {
  const api = new FakeApi();
  for (const bad of ["../x.txt", "C:\\Windows\\win.ini", "/etc/passwd", "sub/../../x"]) {
    await expect(api.gitDiscard(SEEDED, ["src/queries/report.sql", bad])).rejects.toThrow("Path must stay inside the worktree");
  }
  await expect(api.gitStage(SEEDED, ["src/queries/report.sql", "ghost.txt"])).rejects.toThrow("pathspec 'ghost.txt' did not match any files");
  expect(letters(await api.gitStatus(SEEDED), "src/queries/report.sql")).toEqual([".", "M"]);
});

test("the git commands are commands: they log and fail on request, and a worktree-less session is refused", async () => {
  const api = new FakeApi();
  api.failNext("gitStage", "index.lock exists");
  await expect(api.gitStage(SEEDED, ["src/queries/report.sql"])).rejects.toThrow("index.lock exists");
  expect(letters(await api.gitStatus(SEEDED), "src/queries/report.sql")).toEqual([".", "M"]);
  api.sessions.find(s => s.id === "s-exit")!.worktree = null;
  await expect(api.gitDiff("s-exit", "x", false)).rejects.toThrow("This session has no worktree");
  const review = (await api.gitStatus(SEEDED)).review!;
  await expect(api.gitCommit("s-exit", "m", review)).rejects.toThrow("This session has no worktree");
});
