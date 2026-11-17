import { expect, test, vi } from "vitest";
import { PROJECT_COLORS } from "../features/sidebar/colors";
import { FakeApi } from "./fake";

// The seed ids below are what later milestones' tests rely on (M1-T03).
test("seed projects: a is a group of api and mobile, b and c are single repos, colours 0 to 2", async () => {
  const projects = await new FakeApi().projectsList();
  expect(projects.map(p => [p.id, p.name, p.kind, p.color, p.hidden])).toEqual([
    ["a", "Project A", "group", PROJECT_COLORS[0], false],
    ["b", "Project B", "repo", PROJECT_COLORS[1], false],
    ["c", "Project C", "repo", PROJECT_COLORS[2], false],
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
test("projectAdd group adds one project with its repos, announces the list and takes the next colour", async () => {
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
  expect(added).toMatchObject({ name: "suite", kind: "group", color: PROJECT_COLORS[3], hidden: false });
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
  await api.projectRemove("b");
  expect((await api.projectsList()).map(x => x.id)).toEqual(["a", "c"]);
  expect(seen).toHaveBeenCalledOnce();
  await expect(api.projectRemove("b")).rejects.toThrow("not found");
});
