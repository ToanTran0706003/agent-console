import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

const button = (name: string) => screen.getByRole("button", { name });
async function openProjects(user: ReturnType<typeof renderWithApi>["user"]) {
  await user.click(await screen.findByRole("button", { name: "Projects" }));
}

async function setup(empty = false) {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  if (empty) {
    api.seed.projects = [];
    api.seed.sessions = [];
  }
  const view = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Projects" });
  return view;
}

it("starts with Ctrl+N, adds a project and selects it in the same session dialog", async () => {
  const { api, user } = await setup(true);
  api.nextFolder = "C:/fresh";
  api.seed.scans["C:/fresh"] = { kind: "repo", path: "C:/fresh", name: "fresh",
    repos: [{ name: "fresh", path: "C:/fresh", default_branch: "main" }] };
  await user.keyboard("{Control>}n{/Control}");
  const form = within(await screen.findByRole("dialog", { name: "New session" }));
  await user.click(form.getByRole("button", { name: "Add project" }));
  await user.click(screen.getByRole("button", { name: /Browse folder/i }));
  const back = within(await screen.findByRole("dialog", { name: "New session" }));
  expect(back.getByLabelText("Project")).toHaveDisplayValue("fresh");
  expect(api.calls.filter(c => c.name === "projectAdd")).toHaveLength(1);
  expect(api.calls.some(c => c.name === "sessionCreate")).toBe(false);
});

it("shows the missing local folder while keeping the remote mapping visible", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  const project = api.seed.projects[0]!;
  project.root_path = null;
  for (const repo of project.repos) repo.path = null;
  await api.hostSetRepoPath("wsl:Ubuntu", "a-api", "/srv/project/api");
  const { user } = renderWithApi(<App />, api);
  await openProjects(user);
  const form = within(screen.getByRole("dialog"));
  expect(await form.findAllByText("No local project folder")).toHaveLength(2);
  expect(form.getByText("Repositories")).toBeVisible();
  expect(await form.findByText("/srv/project/api")).toBeVisible();
});
it("edits by id through refresh and requires explicit removal with a safe cancel", async () => {
  const { api, user } = await setup();
  await openProjects(user);
  expect(within(screen.getByRole("dialog")).getByRole("button", { pressed: true })).toHaveFocus();
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Project B" }));
  act(() => api.emit("projects-changed", [...api.seed.projects].reverse()));
  const name = screen.getByLabelText("Name");
  expect(name).toHaveValue("Project B");
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  await user.type(name, " discard");
  await user.click(button("Cancel"));
  expect(name).toHaveValue("Project B");
  await user.clear(name);
  await user.type(name, "Renamed");
  await user.click(button("Save"));
  await waitFor(() => expect(api.calls.filter(c => c.name === "projectUpdate")).toEqual([
    { name: "projectUpdate", args: ["b", { name: "Renamed" }] },
  ]));
  await user.click(button("Remove project"));
  expect(screen.getByRole("dialog")).toHaveTextContent(/files.*disk/i);
  expect(button("Cancel")).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(api.calls.some(c => c.name === "projectRemove")).toBe(false);
  await user.click(button("Remove project"));
  await user.click(button("Remove project"));
  await waitFor(() => expect(api.calls.filter(c => c.name === "projectRemove")).toEqual([{ name: "projectRemove", args: ["b"] }]));
  expect(api.calls.some(c => c.name === "sessionDelete" || c.name === "cleanupRun")).toBe(false);
});

it("opens Projects from the palette, rejects relative paths and registers the selected remote repository", async () => {
  const { api, user } = await setup();
  await user.keyboard("{Control>}k{/Control}projects{Enter}");
  await user.click(await screen.findByRole("button", { name: "Register on a machine" }));
  await user.selectOptions(await screen.findByLabelText("Machine"), "ssh:build-box");
  const path = await screen.findByLabelText("Repository path on host");
  await waitFor(() => expect(path).toBeEnabled());
  await user.clear(path);
  await user.type(path, "../bad");
  expect(button("Save")).toBeDisabled();
  await user.clear(path);
  await user.type(path, "/srv/api");
  const save = vi.spyOn(api, "hostSetRepoPath").mockRejectedValueOnce(new Error("offline"));
  await user.click(button("Save"));
  await screen.findByRole("alert");
  await user.click(button("Save"));
  expect(save).toHaveBeenCalledTimes(2);
  expect(await api.hostRepoPath("ssh:build-box", "a-api")).toBe("/srv/api");
});

it("registers WSL from Add project, edits and removes only the mapping", async () => {
  const { api, user } = await setup();
  await openProjects(user);
  await user.click(button("Add project"));
  await user.click(within(screen.getByRole("dialog", { name: "Add a project" })).getByRole("button", { name: /Register on a machine/ }));
  await user.selectOptions(screen.getByLabelText("Machine"), "wsl:Ubuntu");
  const path = await screen.findByLabelText("Repository path on host");
  await waitFor(() => expect(path).toBeEnabled());
  await user.type(path, "/work/api");
  await user.click(within(screen.getByRole("dialog", { name: "Register on a machine" })).getByRole("button", { name: "Save" }));
  const row = (await screen.findByText("/work/api")).closest(".repo-mapping")!;
  expect(row.querySelector("svg")).toBeTruthy();
  expect(row).toContainElement(button("Edit mapping"));
  expect(row).toContainElement(button("Remove mapping"));
  await user.click(button("Edit mapping"));
  const edit = await screen.findByDisplayValue("/work/api");
  await user.type(edit, "-two");
  await user.click(button("Save"));
  await screen.findByText("/work/api-two");
  await user.click(button("Remove mapping"));
  await user.click(button("Cancel"));
  expect(await api.hostRepoPath("wsl:Ubuntu", "a-api")).toBe("/work/api-two");
  await user.click(button("Remove mapping"));
  await user.click(button("Remove mapping"));
  await waitFor(async () => expect(await api.hostRepoPath("wsl:Ubuntu", "a-api")).toBeNull());
  expect(api.calls.some(c => c.name === "projectRemove")).toBe(false);
});

it("preserves a session draft when adding a project is cancelled", async () => {
  const { user } = await setup();
  await user.click(button("New session"));
  await user.type(screen.getByLabelText("Session name"), "Keep this");
  await user.click(button("Add project"));
  await user.keyboard("{Escape}");
  expect(screen.getByLabelText("Session name")).toHaveValue("Keep this");
});

it("recovers a failed project list and offers an action for an empty folder", async () => {
  const api = previewFake("projects-folder");
  api.seed.settings.language = "en";
  vi.spyOn(api, "projectsList").mockRejectedValueOnce(new Error("offline"));
  const { user } = renderWithApi(<App />, api);
  const sidebar = within(await screen.findByRole("navigation", { name: "Projects" }));
  expect(await sidebar.findByTitle(/load the workspace/)).toBeVisible();
  expect(sidebar.getByRole("button", { name: "Retry" })).toHaveClass("btn-ghost");
  await openProjects(user);
  const form = within(screen.getByRole("dialog"));
  expect(form.getByRole("button", { name: "Retry" })).toHaveFocus();
  expect(form.getByRole("alert").querySelector("details")).toHaveTextContent("offline");
  await user.click(form.getByRole("button", { name: "Retry" }));
  await form.findByText("This folder has no Git.");
  expect(form.queryByRole("button", { name: "Register on a machine" })).toBeNull();
  expect(form.getByRole("button", { name: "Add project" })).toBeEnabled();
});

it("discards a late path read after changing repositories", async () => {
  const { api, user } = await setup();
  await openProjects(user);
  await screen.findByText("mobile");
  let release!: (path: string) => void;
  vi.spyOn(api, "hostRepoPath").mockImplementationOnce(() => new Promise(resolve => { release = resolve; }));
  await user.click(button("Register on a machine"));
  await user.selectOptions(screen.getByLabelText("Repository"), "a-mobile");
  const input = screen.getByLabelText("Repository path on host");
  await waitFor(() => expect(input).toBeEnabled());
  await act(async () => release("/stale"));
  expect(input).toHaveValue("");
});

it("resumes New session on WSL after registering the repo path", async () => {
  const { user } = await setup();
  await user.click(button("New session"));
  const session = within(screen.getByRole("dialog", { name: "New session" }));
  const machine = session.getByLabelText("Machine");
  await waitFor(() => expect(machine).toBeEnabled());
  const ubuntu = within(machine).getByRole("option", { name: "Ubuntu" });
  expect(ubuntu).toBeDisabled();
  expect(machine).toHaveValue("local");
  await user.click(session.getByRole("button", { name: "Add project" }));
  await user.click(screen.getByRole("button", { name: /Register on a machine/ }));
  const mapping = within(screen.getByRole("dialog", { name: "Register on a machine" }));
  await user.selectOptions(mapping.getByLabelText("Machine"), "wsl:Ubuntu");
  await user.type(mapping.getByLabelText("Repository path on host"), "/work/api");
  await user.click(mapping.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(machine).toHaveValue("wsl:Ubuntu"));
  await waitFor(() => expect(session.getByRole("button", { name: "Create session" })).toBeEnabled());
  expect(ubuntu).toBeEnabled();
  expect(session.getByText("/work/api")).toBeVisible();
});
