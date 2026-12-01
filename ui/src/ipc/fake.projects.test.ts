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
  await api.projectRemove("b");
  expect((await api.projectsList()).map(x => x.id)).toEqual(["a", "c"]);
  expect(seen).toHaveBeenCalledOnce();
  await expect(api.projectRemove("b")).rejects.toThrow("not found");
});
