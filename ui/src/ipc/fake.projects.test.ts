import { expect, test, vi } from "vitest";
import { PROJECT_COLORS } from "../features/sidebar/colors";
import { FakeApi } from "./fake";

// The seed ids below are what later milestones' tests rely on (M1-T03).
// M20-T18: a and b keep legacy colours, so the screens show the old-to-new mapping; c has none.
test("seed projects: a is a group of api and mobile, b and c are single repos; a and b hold legacy colours, c none", async () => {
  const projects = await new FakeApi().projectsList();
  expect(projects.map(p => [p.id, p.name, p.kind, p.color, p.hidden])).toEqual([
    ["a", "Project A", "group", PROJECT_COLORS[0], false],
    ["b", "Project B", "repo", PROJECT_COLORS[1], false],
    ["c", "Project C", "repo", "", false],
  ]);
  expect(projects.map(p => p.repos.map(r => [r.id, r.name]))).toEqual([
    [
      ["a-api", "api"],
      ["a-mobile", "mobile"],
    ],
    [["b-main", "project-b"]],
    [["c-main", "project-c"]],
  ]);
});

test("projectScanFolder answers from the seed and rejects an unknown folder", async () => {
  const api = new FakeApi();
  api.seed.scans["C:\\code\\notes"] = { kind: "no_git", path: "C:\\code\\notes", name: "notes", repos: [] };
  expect((await api.projectScanFolder("C:\\code\\notes")).kind).toBe("no_git");
  await expect(api.projectScanFolder("C:\\nowhere")).rejects.toThrow("Folder does not exist: C:\\nowhere");
});

// S-AP-5
test("new_project_has_no_colour: projectAdd group adds one project with its repos, announces the list and gives it no colour", async () => {
  const api = new FakeApi();
  api.seed.scans["C:\\code\\suite"] = {
    kind: "multi_repo",
    path: "C:\\code\\suite",
    name: "suite",
    repos: [
      { name: "api", path: "C:\\code\\suite\\api", default_branch: "main" },
      { name: "web", path: "C:\\code\\suite\\web", default_branch: "main" },
    ],
  };
  const seen = vi.fn();
  api.on("projects-changed", seen);
  const [added] = await api.projectAdd({ path: "C:\\code\\suite", mode: "group" });
  expect(added).toMatchObject({ name: "suite", kind: "group", color: "", hidden: false });
  expect(added?.repos.map(r => r.name)).toEqual(["api", "web"]);
  expect(seen).toHaveBeenCalledOnce();
  expect(seen.mock.calls[0]?.[0]).toHaveLength(4);
  // the same folder again, split by repo: no project is named api or web yet, so this works
  const separate = await api.projectAdd({ path: "C:\\code\\suite", mode: "separate" });
  expect(separate.map(p => p.name)).toEqual(["api", "web"]);
});

test("projectAdd refuses a taken name (ignoring case), a mode that does not fit and adds nothing", async () => {
  const api = new FakeApi();
  const path = "C:\\else\\project b";
  api.seed.scans[path] = { kind: "no_git", path, name: "project b", repos: [] };
  await expect(api.projectAdd({ path, mode: "folder" })).rejects.toThrow('A project named "project b" already exists');
  await expect(api.projectAdd({ path, mode: "repo" })).rejects.toThrow("Not a single Git repository");
  await expect(api.projectAdd({ path, mode: "group" })).rejects.toThrow("Not a folder with several Git repositories");
  expect(await api.projectsList()).toHaveLength(3);
});

test("projectAdd repo takes a repo that sits inside a scanned folder by its own path", async () => {
  const api = new FakeApi();
  const repo = { name: "solo", path: "C:\\code\\wrapper\\solo", default_branch: "main" };
  api.seed.scans["C:\\code\\wrapper"] = { kind: "repo", path: "C:\\code\\wrapper", name: "wrapper", repos: [repo] };
  const [added] = await api.projectAdd({ path: repo.path, mode: "repo" });
  expect(added).toMatchObject({ name: "solo", kind: "repo", root_path: repo.path });
});

test("projectAddRemote emits the complete project and host mapping together", async () => {
  const api = new FakeApi();
  api.seed.projects = [];
  const { id: host_id } = await api.hostsAddSsh("fixture");
  await api.hostUpdate(host_id, { work_root: "/fixture/work" });
  const seen = vi.fn();
  api.on("projects-changed", projects => seen(projects, api.hostRepoPath(host_id, projects[0]!.repos[0]!.id)));

  const project = await api.projectAddRemote({ name: "  Remote project  ", host_id, path: "/fixture//./Repo/" });
  expect(project).toMatchObject({ name: "Remote project", kind: "repo", root_path: null, sort: 0, color: "", hidden: false });
  expect(project.repos).toMatchObject([{ name: "Repo", path: null, project_id: project.id, default_branch: "main" }]);
  expect(seen).toHaveBeenCalledOnce();
  expect(seen.mock.calls[0]![0]).toEqual([project]);
  await expect(seen.mock.calls[0]![1]).resolves.toBe("/fixture/Repo");

  await expect(api.projectAddRemote({ name: "Duplicate", host_id, path: "/fixture/Repo" })).rejects.toThrow("[repository_location_taken]");
  await expect(api.projectAddRemote({ name: "remote PROJECT", host_id, path: "/fixture/repo" })).rejects.toThrow("[project_name_taken]");
  await expect(api.hostRemove(host_id)).rejects.toThrow("[host_in_use]");
  expect(await api.projectsList()).toEqual([project]);
  expect(seen).toHaveBeenCalledOnce();
  await expect(api.projectAddRemote({ name: "Different case", host_id, path: "/fixture/repo" })).resolves.toMatchObject({ sort: 1 });
});

test("projectAddRemote validates the name, host and POSIX checkout before writing", async () => {
  const api = new FakeApi();
  const { id: host_id } = await api.hostsAddSsh("fixture");
  const input = { name: "Remote", host_id, path: "/fixture/repo" };
  await expect(api.projectAddRemote({ ...input, name: " " })).rejects.toThrow("[project_name_required]");
  await expect(api.projectAddRemote({ ...input, name: "a/b" })).rejects.toThrow("[invalid_project_name]");
  await expect(api.projectAddRemote({ ...input, host_id: "missing" })).rejects.toThrow("[not_found]");
  await expect(api.projectAddRemote({ ...input, host_id: "local" })).rejects.toThrow("[host_unreachable]");
  await expect(api.projectAddRemote(input)).rejects.toThrow("[invalid_host_work_folder]");
  await api.hostUpdate(host_id, { work_root: "/fixture/work" });
  await expect(api.projectAddRemote({ ...input, path: "/fixture/../repo" })).rejects.toThrow("[remote_repository_invalid]");
  await api.hostUpdate(host_id, { enabled: false });
  await expect(api.projectAddRemote(input)).rejects.toThrow("[host_unreachable]");
  expect(await api.projectsList()).toHaveLength(3);
});
test("attaching creates a member and detaching preserves siblings, their mappings and local checkouts", async () => {
  const api = new FakeApi();
  const { id: host_id } = await api.hostsAddSsh("membership");
  await api.hostUpdate(host_id, { work_root: "/fixture/work" });
  const original = await api.projectCreate("membership-fixture", "C:\\fixture");
  const member = original.repos[0]!;
  await expect(api.projectDetachRepo(original.id, member.id)).rejects.toThrow("[last_repository]");
  const input = { project_id: original.id, host_id, path: "/fixture/sibling" };
  const config = { ...original.config, ledger: { path: "ledger.md", template: "Ledger" } };
  await api.projectUpdate(original.id, { config });
  await expect(api.projectAttachRepo(input)).rejects.toThrow("[conflict]");
  await api.projectUpdate(original.id, { config: original.config });
  const group = await api.projectAttachRepo(input);
  const sibling = group.repos[1]!;
  expect(group).toMatchObject({ kind: "group", root_path: null, repos: [member, { path: null }] });
  await expect(api.projectAttachRepo({ ...input, project_id: "a" })).rejects.toThrow("[repository_location_taken]");
  await expect(api.projectDetachRepo("a", sibling.id)).rejects.toThrow("[not_found]");
  const detached = await api.projectDetachRepo(group.id, member.id);
  expect(detached.repos).toEqual([sibling]);
  expect(await api.hostRepoPath(host_id, sibling.id)).toBe(input.path);
  const reattached = await api.projectAttachRepo({ project_id: group.id, host_id: "local", path: member.path! });
  expect(reattached.repos[1]).toMatchObject({ path: member.path });
  expect(reattached.repos[1]?.id).not.toBe(member.id);
  await api.projectDetachRepo(group.id, sibling.id);
  expect(await api.hostRepoPath(host_id, sibling.id)).toBeNull();
  await expect(api.projectDetachRepo("a", "a-api")).rejects.toThrow("[repository_in_use]");
});
test("a Windows copy joins a remote-first repo and permits unlinking its offline remote copy", async () => {
  const api = new FakeApi();
  const { id: host_id } = await api.hostsAddSsh("mixed");
  await api.hostUpdate(host_id, { work_root: "/fixture/work" });
  const project = await api.projectAddRemote({ name: "Mixed", host_id, path: "/fixture/remote" });
  const repoId = project.repos[0]!.id;
  const path = "C:\\fixture\\local";
  api.seed.scans[path] = {
    kind: "repo", name: "local", path, repos: [{ name: "local", path, default_branch: "main" }],
  };
  const changed = vi.fn();
  api.on("projects-changed", changed);
  await api.hostUpdate(host_id, { enabled: false });
  await expect(api.hostSetRepoPath(host_id, repoId, null)).rejects.toThrow("[last_location]");
  await expect(api.projectSetLocalRepoPath(project.id, repoId, path + "\\child")).rejects.toThrow("[not_git_repository]");
  await expect(api.hostSetRepoPath(host_id, "a-api", "/fixture//remote/")).rejects.toThrow("[repository_location_taken]");
  expect(changed).not.toHaveBeenCalled();
  const mixed = await api.projectSetLocalRepoPath(project.id, repoId, path);
  expect(mixed.repos).toMatchObject([{ id: repoId, path }]);
  expect(await api.hostRepoPath(host_id, repoId)).toBe("/fixture/remote");
  await api.hostSetRepoPath(host_id, repoId, null);
  await expect(api.projectSetLocalRepoPath(project.id, repoId, null)).rejects.toThrow("[last_location]");
  expect(await api.hostRepoPath(host_id, repoId)).toBeNull();
  expect(changed).toHaveBeenCalledTimes(2);
});

test("projectClone adds a Repo project named after the URL; a URL with 'missing' fails like git", async () => {
  const api = new FakeApi();
  const p = await api.projectClone("https://host/org/shiny.git", "C:\\code");
  expect(p).toMatchObject({ name: "shiny", kind: "repo", root_path: "C:\\code\\shiny" });
  expect(await api.projectsList()).toHaveLength(4);
  await expect(api.projectClone("https://host/org/missing.git", "C:\\code")).rejects.toThrow("fatal: repository not found");
  await expect(api.projectClone("https://host/org/shiny", "C:\\code")).rejects.toThrow('A project named "shiny" already exists');
  expect(await api.projectsList()).toHaveLength(4);
});

test("projectCreate trims the name and refuses names Windows cannot use", async () => {
  const api = new FakeApi();
  expect((await api.projectCreate("  my-project ", "C:\\code")).name).toBe("my-project");
  for (const bad of ["", "a/b", "a\\b", "a:b", "ends."]) {
    await expect(api.projectCreate(bad, "C:\\code")).rejects.toThrow("Invalid project name");
  }
});

// S-SB-8, M20-T18: the same colour rules as the core: "" is no colour, a hex is normalized, anything else is refused.
test("projectUpdate takes an empty string as no colour, normalizes a hex like the core, and refuses the rest", async () => {
  const api = new FakeApi();
  expect((await api.projectUpdate("a", { color: "" })).color).toBe("");
  expect((await api.projectUpdate("a", { color: "#ABC" })).color).toBe("#aabbcc");
  expect((await api.projectUpdate("a", { color: "9C4F80" })).color).toBe("#9c4f80");
  for (const bad of [" ", "#", "#12", "#1234", "blue", "##abc"]) {
    await expect(api.projectUpdate("a", { name: "changed", color: bad }), JSON.stringify(bad)).rejects.toThrow("Unknown project colour");
  }
  const a = (await api.projectsList()).find(x => x.id === "a")!;
  expect(a.color).toBe("#9c4f80");
  expect(a.name).toBe("Project A");
});

test("projectUpdate patches fields, announces the list, and refuses a taken name or an unknown colour without applying anything", async () => {
  const api = new FakeApi();
  const seen = vi.fn();
  api.on("projects-changed", seen);
  const p = await api.projectUpdate("c", { hidden: true, color: PROJECT_COLORS[3], name: " Renamed " });
  expect(p).toMatchObject({ hidden: true, color: PROJECT_COLORS[3], name: "Renamed" });
  expect(seen).toHaveBeenCalledOnce();
  await expect(api.projectUpdate("b", { name: "renamed" })).rejects.toThrow('A project named "renamed" already exists');
  await expect(api.projectUpdate("b", { hidden: true, color: "red" })).rejects.toThrow("Unknown project colour");
  expect((await api.projectsList()).find(x => x.id === "b")?.hidden).toBe(false);
  await expect(api.projectUpdate("nope", {})).rejects.toThrow("not found");
});

test("projectRemove drops the project and announces the list", async () => {
  const api = new FakeApi();
  const seen = vi.fn();
  api.on("projects-changed", seen);
  const { token } = await api.projectRemovePreview("b");
  await api.projectRemove("b", token);
  expect((await api.projectsList()).map(x => x.id)).toEqual(["a", "c"]);
  expect(seen).toHaveBeenCalledOnce();
  await expect(api.projectRemove("b", token)).rejects.toThrow("not found");
});
