import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useProjects } from "./projects";

test("load fills the store and projects-changed replaces it", async () => {
  const api = new FakeApi();
  await useProjects.getState().load(api);
  expect(useProjects.getState().projects.map(p => p.name)).toEqual(["Project A", "Project B", "Project C"]);
  const off = api.on("projects-changed", useProjects.getState().setAll);
  api.emit("projects-changed", []);
  expect(useProjects.getState().projects).toEqual([]);
  off();
});
