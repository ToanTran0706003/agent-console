import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";
import { SettingsPage } from "./Settings";

const button = (name: string) => screen.getByRole("button", { name });
async function copyRow(path: string) {
  return within((await screen.findByText(path)).closest<HTMLElement>(".repo-mapping")!);
}
async function openProjects(user: ReturnType<typeof renderWithApi>["user"]) {
  await user.click(await screen.findByRole("button", { name: "Accounts" }));
  await user.click(screen.getByRole("menuitem", { name: "Projects" }));
  return within(await screen.findByRole("region", { name: "Projects" }));
}
async function openRepository(user: ReturnType<typeof renderWithApi>["user"], name = "Project A") {
  const overview = await openProjects(user);
  await user.click(await overview.findByRole("button", { name }));
  return within(await screen.findByRole("region", { name }));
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
it("manage_opens_overview", async () => {
  const { user } = await setup();
  act(() => useUi.getState().openSession("s-wait"));
  const overview = await openProjects(user);
  expect(overview.getByRole("button", { name: "Project A" })).toHaveFocus();
  const row = overview.getByRole("button", { name: "Project B" });
  expect(overview.queryByLabelText("Name")).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
  row.focus();
  await user.keyboard("{Enter}");
  const repository = within(await screen.findByRole("region", { name: "Project B" }));
  expect(useUi.getState().settingsSection).toBe("repo-b");
  expect(repository.getByLabelText("Name")).toHaveFocus();
  expect(repository.getByLabelText("Name")).toHaveValue("Project B");
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.click(within(screen.getByRole("navigation", { name: "Settings breadcrumb" })).getByRole("button", { name: "Projects" }));
  expect(await within(await screen.findByRole("region", { name: "Projects" })).findByRole("button", { name: "Project B" })).toHaveFocus();
  await user.click(button("Back to app"));
  await waitFor(() => expect(button("Accounts")).toHaveFocus());
});
it("finds a repository by path and keeps its settings in page order", async () => {
  const { api, user } = await setup();
  await openProjects(user);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), api.seed.projects[1]!.root_path!);
  expect(await screen.findByRole("option", { name: "Project B" })).toBeVisible();
  await user.keyboard("{ArrowDown}{Enter}");
  const repository = within(await screen.findByRole("region", { name: "Project B" }));
  expect(repository.getAllByRole("heading", { level: 3 }).map(heading => heading.textContent)).toEqual([
    "Project", "Locations", "Branch names", "Worktrees", "Scripts", "Sharing and trust", "Ledger", "Sidebar", "Removal",
  ]);
  const hidden = repository.getByRole("switch", { name: "Hide from sidebar" });
  expect(hidden).not.toBeChecked();
  await user.click(hidden);
  await waitFor(() => expect(hidden).toBeChecked());
  expect(api.calls.filter(call => call.name === "projectUpdate")).toEqual([{ name: "projectUpdate", args: ["b", { hidden: true }] }]);
});
it("returns missing and stale repository targets to the overview without editing another project", async () => {
  const { api, user } = await setup();
  act(() => useUi.getState().openSettings("repo-missing"));
  const overview = within(await screen.findByRole("region", { name: "Projects" }));
  expect(overview.queryByLabelText("Name")).toBeNull();
  await user.click(await overview.findByRole("button", { name: "Project B" }));
  expect(await screen.findByDisplayValue("Project B")).toBeVisible();
  act(() => api.emit("projects-changed", api.seed.projects.filter(project => project.id !== "b")));
  expect(await screen.findByRole("region", { name: "Projects" })).toBeVisible();
  expect(screen.queryByLabelText("Name")).toBeNull();
  expect(api.calls.some(call => call.name === "projectUpdate" || call.name === "projectRemove")).toBe(false);
});
it("keeps the legacy Projects settings route", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  renderWithApi(<SettingsPage initialSection="projects" />, api);
  act(() => setLanguage("en"));
  expect(await screen.findByDisplayValue("Project A")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Add project" })).toBeNull();
});
it("returns from empty Add and keeps the direct Add action", async () => {
  const { user } = await setup(true);
  await user.keyboard("{Control>}k{/Control}add project{Enter}");
  expect(await screen.findByRole("dialog", { name: "Add a project" })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("region", { name: "Projects" })).toBeNull();
  const overview = await openProjects(user);
  expect(overview.getByText("No projects added yet.")).toBeVisible();
  const add = overview.getByRole("button", { name: "Add project" });
  expect(add).toHaveFocus();
  await user.click(add);
  expect(await screen.findByRole("dialog", { name: "Add a project" })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(add).toHaveFocus();
});
it("opens the added repository when the project list event is delayed", async () => {
  const { api, user } = await setup(true);
  const project = previewFake("machines").seed.projects[1]!;
  api.nextFolder = "C:/fresh";
  api.seed.scans[api.nextFolder] = { kind: "repo", path: api.nextFolder, name: "fresh",
    repos: [{ name: "fresh", path: api.nextFolder, default_branch: "main" }] };
  vi.spyOn(api, "projectAdd").mockImplementationOnce(async () => {
    api.seed.projects = [project];
    return [project];
  });
  const overview = await openProjects(user);
  await user.click(overview.getByRole("button", { name: "Add project" }));
  await user.click(await screen.findByRole("button", { name: /Browse folder/i }));
  const repository = within(await screen.findByRole("region", { name: "Project B" }));
  expect(repository.getByLabelText("Name")).toHaveValue("Project B");
  expect(useUi.getState().settingsSection).toBe("repo-b");
});
it("shares the repository write lock between settings fields, locations and navigation", async () => {
  const { api, user } = await setup();
  const repository = await openRepository(user);
  const update = api.projectUpdate.bind(api);
  let release!: () => void;
  vi.spyOn(api, "projectUpdate").mockImplementationOnce(async (id, patch) => {
    await new Promise<void>(resolve => { release = resolve; });
    return update(id, patch);
  });
  const attach = repository.getByRole("button", { name: "Attach repo" });
  const name = repository.getByLabelText("Name");
  await user.type(name, " renamed{Enter}");
  await waitFor(() => expect(attach).toBeDisabled());
  expect(repository.getByRole("button", { name: "Remove project" })).toBeDisabled();
  expect(button("Back to app")).toBeDisabled();
  await act(async () => release());
  expect(await screen.findByRole("heading", { name: "Project A renamed" })).toBeVisible();
  expect(attach).toBeEnabled();
});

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
  const form = await openRepository(user);
  expect(form.getByText("No local project folder")).toBeVisible();
  expect(form.getByText("Repositories")).toBeVisible();
  expect(await form.findByText("/srv/project/api")).toBeVisible();
});
it("edits by id through refresh and requires explicit removal with a safe cancel", async () => {
  const { api, user } = await setup();
  await openRepository(user, "Project B");
  act(() => api.emit("projects-changed", [...api.seed.projects].reverse()));
  const name = screen.getByLabelText("Name");
  expect(name).toHaveValue("Project B");
  await user.type(name, " discard");
  await user.keyboard("{Escape}");
  expect(name).toHaveValue("Project B");
  await user.clear(name);
  await user.type(name, "Renamed");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.calls.filter(c => c.name === "projectUpdate")).toEqual([
    { name: "projectUpdate", args: ["b", { name: "Renamed" }] },
  ]));
  await user.click(button("Remove project"));
  const dialog = await screen.findByRole("dialog", { name: "Remove “Renamed”?" });
  expect(dialog).toHaveAccessibleDescription(/repository folders stay|folders stay on disk/i);
  expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(api.calls.some(c => c.name === "projectRemove")).toBe(false);
  expect(button("Remove project")).toHaveFocus();
  await user.click(button("Remove project"));
  await user.click(await within(screen.getByRole("dialog")).findByRole("button", { name: "Remove project" }));
  await waitFor(() => expect(api.calls.filter(c => c.name === "projectRemove")).toEqual([{ name: "projectRemove", args: ["b", expect.any(String)] }]));
  expect(api.calls.some(c => c.name === "sessionDelete" || c.name === "cleanupRun")).toBe(false);
});

it("changed_checkout_set_blocks_removal", async () => {
  const { api, user } = await setup();
  const project = await openRepository(user);
  await user.click(project.getByRole("button", { name: "Remove project" }));
  const review = screen.getByRole("dialog", { name: "Remove “Project A”?" });
  const confirm = within(review).getByRole("button", { name: "Remove project" });
  await waitFor(() => expect(confirm).toBeEnabled());
  await api.tabsOpen({ kind: "terminal", session_id: "s-a1", target: null });
  await user.click(confirm);
  expect(api.calls.filter(call => call.name === "projectRemove")).toHaveLength(0);
  expect(await within(review).findByText("1 terminal tab will close")).toBeVisible();
  expect(within(review).getByRole("button", { name: "Cancel" })).toHaveFocus();
});

async function removalReview(user: ReturnType<typeof renderWithApi>["user"]) {
  const project = await openRepository(user);
  await user.click(project.getByRole("button", { name: "Remove project" }));
  const dialog = screen.getByRole("dialog", { name: "Remove “Project A”?" });
  const review = within(dialog);
  const confirm = () => review.getByRole("button", { name: "Remove project" });
  await waitFor(() => expect(confirm()).toBeEnabled());
  return { review, confirm };
}

it("reviews a project with no sessions", async () => {
  const { api, user } = await setup();
  api.seed.sessions = api.seed.sessions.filter(session => session.project_id !== "a");
  const { review, confirm } = await removalReview(user);
  expect(review.getByText("This project has no sessions.")).toBeVisible();
  await user.click(confirm());
  expect(api.calls.filter(call => call.name === "projectRemove")).toEqual([{ name: "projectRemove", args: ["a", expect.any(String)] }]);
});

it("groups checkouts and sessions by machine, including sessions without a worktree", async () => {
  const { api, user } = await setup();
  const local = api.seed.sessions.find(session => session.id === "s-a1")!;
  const shared = api.seed.sessions.find(session => session.id === "s-a2")!;
  const remote = api.seed.sessions.find(session => session.id === "s-a3")!;
  const noWorktree = api.seed.sessions.find(session => session.id === "s-run")!;
  shared.worktree = local.worktree;
  remote.host_id = noWorktree.host_id = "ssh:build-box";
  noWorktree.worktree = null;
  await api.tabsOpen({ kind: "terminal", session_id: local.id, target: null });
  await api.tabsOpen({ kind: "terminal", session_id: shared.id, target: null });
  await api.tabsOpen({ kind: "terminal", session_id: "s-wait", target: null });
  const { review } = await removalReview(user);
  const windows = within(review.getByText("This computer").closest("li")!);
  const ssh = within(review.getByText("build-box").closest("li")!);
  expect(windows.getAllByText(local.worktree!.path)).toHaveLength(1);
  expect(windows.getByText(local.title)).toBeVisible();
  expect(windows.getByText(shared.title)).toBeVisible();
  expect(windows.getByText("2 terminal tabs will close")).toBeVisible();
  expect(ssh.getByText(remote.worktree!.path)).toBeVisible();
  expect(ssh.getByText(remote.title)).toBeVisible();
  const noWorktreeLabel = ssh.getByText("No separate worktree (uses the repository folder)");
  const noWorktreeWorkspace = within(noWorktreeLabel.closest("li")!);
  expect(noWorktreeWorkspace.getByText(noWorktree.title)).toBeVisible();
  const checkout = within(ssh.getByText(remote.worktree!.path).closest("li")!);
  expect(checkout.queryByText(noWorktree.title)).toBeNull();
  expect(review.queryByText("1 terminal tab will close")).toBeNull();
});

it.each(["sessionsList", "tabsGet", "projectRemovePreview"] as const)("requires a fresh review after %s fails", async method => {
  const { api, user } = await setup();
  const { review, confirm } = await removalReview(user);
  api.failNext(method, "[io] Review unavailable");
  await user.click(confirm());
  expect(await review.findByRole("alert")).toHaveTextContent("Couldn’t check sessions and terminal tabs.");
  expect(review.queryByRole("button", { name: "Remove project" })).toBeNull();
  expect(api.calls.filter(call => call.name === "projectRemove")).toHaveLength(0);
  await user.click(review.getByRole("button", { name: "Retry" }));
  await waitFor(() => expect(confirm()).toBeEnabled());
  expect(api.calls.filter(call => call.name === "projectRemove")).toHaveLength(0);
  await user.click(confirm());
  expect(api.calls.filter(call => call.name === "projectRemove")).toEqual([{ name: "projectRemove", args: ["a", expect.any(String)] }]);
});

it("blocks changed session membership even when the count stays the same", async () => {
  const { api, user } = await setup();
  const { review, confirm } = await removalReview(user);
  const index = api.seed.sessions.findIndex(session => session.id === "s-a1");
  const removed = api.seed.sessions[index]!;
  api.seed.sessions[index] = { ...removed, id: "replacement-session", title: "Replacement session" };
  await user.dblClick(confirm());
  expect(await review.findByRole("alert")).toHaveTextContent("The review changed.");
  expect(review.getByText("Replacement session")).toBeVisible();
  expect(review.queryByText(removed.title)).toBeNull();
  expect(api.calls.filter(call => call.name === "projectRemove")).toHaveLength(0);
  await user.click(confirm());
  expect(api.calls.filter(call => call.name === "projectRemove")).toEqual([{ name: "projectRemove", args: ["a", expect.any(String)] }]);
});

it("only submits one removal while confirmation is pending", async () => {
  const { api, user } = await setup();
  const { review, confirm } = await removalReview(user);
  const tabs = await api.tabsGet();
  let release!: () => void;
  const reads = vi.spyOn(api, "tabsGet").mockImplementationOnce(async () => {
    await new Promise<void>(resolve => { release = resolve; });
    return tabs;
  });
  await user.dblClick(confirm());
  expect(reads).toHaveBeenCalledTimes(1);
  expect(confirm()).toBeDisabled();
  expect(review.getByRole("button", { name: "Cancel" })).toBeDisabled();
  await user.keyboard("{Escape}");
  expect(screen.getByRole("dialog")).toBeVisible();
  await act(async () => release());
  expect(api.calls.filter(call => call.name === "projectRemove")).toEqual([{ name: "projectRemove", args: ["a", expect.any(String)] }]);
});

it("shows a backend refusal and retries removal of the reviewed project", async () => {
  const { api, user } = await setup();
  const { review, confirm } = await removalReview(user);
  api.failNext("projectRemove", "[busy] Stop the project task before removing");
  await user.click(confirm());
  expect(await review.findByRole("alert")).toHaveTextContent("Stop the project task before removing");
  expect(confirm()).toBeEnabled();
  await user.click(confirm());
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.calls.filter(call => call.name === "projectRemove")).toEqual([
    { name: "projectRemove", args: ["a", expect.any(String)] }, { name: "projectRemove", args: ["a", expect.any(String)] },
  ]);
});

it("shows the loss counts and asks again if chat arrives while sending the token", async () => {
  const { api, user } = await setup();
  const count = api.seed.sessions.filter(session => session.project_id === "a").length;
  api.seed.transcripts = { "s-a1": [{ seq: 1, at: "", event: { type: "notice", text: "reviewed" } }] };
  const { review, confirm } = await removalReview(user);
  expect(review.getByText(`Remove ${count} sessions, 0 queued messages and 1 chat items? Repository folders stay.`)).toBeVisible();
  const remove = api.projectRemove.bind(api);
  const writes = vi.spyOn(api, "projectRemove").mockImplementationOnce(async (id, token) => {
    api.seed.transcripts["s-a1"]!.push({ seq: 2, at: "", event: { type: "notice", text: "new work" } });
    return remove(id, token);
  });
  await user.click(confirm());
  expect(await review.findByRole("alert")).toHaveTextContent("The review changed.");
  expect(review.getByText(`Remove ${count} sessions, 0 queued messages and 2 chat items? Repository folders stay.`)).toBeVisible();
  expect(review.getByRole("button", { name: "Cancel" })).toHaveFocus();
  expect(writes).toHaveBeenCalledTimes(1);
  expect(api.seed.projects.some(project => project.id === "a")).toBe(true);
  await user.click(confirm());
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(writes).toHaveBeenCalledTimes(2);
  expect(writes.mock.calls[0]?.[1]).not.toBe(writes.mock.calls[1]?.[1]);
});

it("reports committed removal with cleanup pending", async () => {
  const { api, user } = await setup();
  const remove = api.projectRemove.bind(api);
  vi.spyOn(api, "projectRemove").mockImplementationOnce(async (id, token) => {
    await remove(id, token);
    return { cleanup_pending: true };
  });
  const { confirm } = await removalReview(user);
  await user.click(confirm());
  expect(await screen.findByText("Removed, cleanup pending")).toBeVisible();
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("drops a pending confirmation if the reviewed project disappears", async () => {
  const { api, user } = await setup();
  const { confirm } = await removalReview(user);
  const tabs = await api.tabsGet();
  let release!: () => void;
  vi.spyOn(api, "tabsGet").mockImplementationOnce(async () => {
    await new Promise<void>(resolve => { release = resolve; });
    return tabs;
  });
  await user.click(confirm());
  act(() => api.emit("projects-changed", api.seed.projects.filter(project => project.id !== "a")));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await act(async () => release());
  expect(api.calls.filter(call => call.name === "projectRemove")).toHaveLength(0);
});

it("opens Projects from the palette, rejects relative paths and registers the selected remote repository", async () => {
  const { api, user } = await setup();
  await user.keyboard("{Control>}k{/Control}projects{Enter}");
  const overview = within(await screen.findByRole("region", { name: "Projects" }));
  await user.click(await overview.findByRole("button", { name: "Project A" }));
  const repo = within(await screen.findByRole("region", { name: "api" }));
  const map = repo.getByRole("button", { name: "Map copy" });
  await waitFor(() => expect(map).toBeEnabled());
  await user.click(map);
  await user.selectOptions(await screen.findByLabelText("Choose machine"), "ssh:build-box");
  const path = await screen.findByLabelText("Repo path");
  await waitFor(() => expect(path).toBeEnabled());
  await user.clear(path);
  await user.type(path, "../bad");
  expect(button("Map copy")).toBeDisabled();
  await user.clear(path);
  await user.type(path, "/srv/api");
  const save = vi.spyOn(api, "hostSetRepoPath").mockRejectedValueOnce(new Error("offline"));
  await user.click(button("Map copy"));
  await screen.findByRole("alert");
  await user.click(button("Map copy"));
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
  const remote = within(row as HTMLElement);
  expect(remote.getByRole("button", { name: "Unlink copy" })).toBeVisible();
  await user.click(remote.getByRole("button", { name: "Edit path" }));
  const edit = await screen.findByDisplayValue("/work/api");
  await user.type(edit, "-two");
  await user.click(button("Save"));
  await user.click((await copyRow("/work/api-two")).getByRole("button", { name: "Unlink copy" }));
  const unlinkDialog = () => within(screen.getByRole("dialog", { name: "Unlink api?" }));
  await user.click(unlinkDialog().getByRole("button", { name: "Cancel" }));
  expect(await api.hostRepoPath("wsl:Ubuntu", "a-api")).toBe("/work/api-two");
  await user.click((await copyRow("/work/api-two")).getByRole("button", { name: "Unlink copy" }));
  await user.click(unlinkDialog().getByRole("button", { name: "Unlink copy" }));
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
  const form = await openProjects(user);
  expect(form.getByRole("button", { name: "Retry" })).toHaveFocus();
  expect(form.getByRole("alert").querySelector("details")).toHaveTextContent("offline");
  await user.click(form.getByRole("button", { name: "Retry" }));
  expect(form.queryByRole("button", { name: "Register on a machine" })).toBeNull();
  expect(form.getByRole("button", { name: "Add project" })).toBeEnabled();
  await user.click(await form.findByRole("button", { name: "Project A" }));
  expect(await screen.findByText("This folder has no Git.")).toBeVisible();
});
it("focuses Retry when project locations fail to load", async () => {
  const { api, user } = await setup();
  vi.spyOn(api, "hostRepoPath").mockRejectedValueOnce(new Error("offline"));
  const repository = await openRepository(user);
  const retry = await repository.findByRole("button", { name: "Retry" });
  expect(retry).toHaveFocus();
  await user.click(retry);
  await waitFor(() => expect(repository.queryByRole("button", { name: "Retry" })).toBeNull());
});

it("discards a late path read after changing repositories", async () => {
  const { api, user } = await setup();
  await openProjects(user);
  await screen.findByRole("region", { name: "Projects" });
  let release!: (path: string) => void;
  vi.spyOn(api, "hostRepoPath").mockImplementationOnce(() => new Promise(resolve => { release = resolve; }));
  await user.click(button("Add project"));
  await user.click(screen.getByRole("button", { name: /Register on a machine/ }));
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

const remoteAdd = { name: /Add repo from a machine/ };
const remotePath = "Repo path";

it("empty_list_adds_remote", async () => {
  const { api, user } = await setup(true);
  await user.keyboard("{Control>}n{/Control}");
  const session = within(await screen.findByRole("dialog", { name: "New session" }));
  await user.click(session.getByRole("button", { name: "Add project" }));
  await user.click(screen.getByRole("button", remoteAdd));
  const add = within(screen.getByRole("dialog", { name: "Add repo from a machine" }));
  await user.selectOptions(add.getByLabelText("Choose machine"), "ssh:build-box");
  await user.type(add.getByLabelText(remotePath), "repo");
  await user.type(add.getByLabelText("Project name"), "Build services");
  expect(add.getByRole("button", { name: "Add project" })).toBeDisabled();
  await user.clear(add.getByLabelText(remotePath));
  await user.type(add.getByLabelText(remotePath), "/srv/services");
  await user.click(add.getByRole("button", { name: "Add project" }));

  const [project] = api.seed.projects;
  expect(project?.root_path).toBeNull();
  expect(project?.repos[0]?.path).toBeNull();
  await waitFor(() => expect(session.getByLabelText("Project")).toHaveValue(project!.id));
  expect(session.getByLabelText("Repository")).toHaveValue(project!.repos[0]!.id);
  expect(session.getByLabelText("Machine")).toHaveValue("ssh:build-box");
  expect(api.calls.filter(c => ["projectAddRemote", "pickFolder", "projectClone"].includes(c.name))).toEqual([
    { name: "projectAddRemote", args: [{ name: "Build services", host_id: "ssh:build-box", path: "/srv/services" }] },
  ]);
});

it("opens machine setup when no remote machines exist", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  api.seed.projects = [];
  api.seed.sessions = [];
  api.seed.hosts = api.seed.hosts.filter(host => host.kind === "local");
  const { user } = renderWithApi(<App />, api);
  await openProjects(user);
  await user.click(button("Add project"));
  await user.click(screen.getByRole("button", remoteAdd));
  await user.click(button("Add machine"));
  expect(await screen.findByRole("dialog", { name: "Machines" })).toBeVisible();
});

it("does not offer a disabled machine for remote add", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.enabled = false;
  const { user } = renderWithApi(<App />, api);
  await openProjects(user);
  await user.click(button("Add project"));
  await user.click(screen.getByRole("button", remoteAdd));
  const machines = within(await screen.findByLabelText("Choose machine"));
  expect(machines.queryByRole("option", { name: "Ubuntu" })).toBeNull();
  expect(machines.getByRole("option", { name: "build-box" })).toBeEnabled();
});

it("keeps the remote name and path after a refusal", async () => {
  const { api, user } = await setup(true);
  vi.spyOn(api, "projectAddRemote").mockRejectedValueOnce(new Error("[repository_location_taken] Location already registered"));
  await openProjects(user);
  await user.click(button("Add project"));
  await user.click(screen.getByRole("button", remoteAdd));
  const add = within(screen.getByRole("dialog", { name: "Add repo from a machine" }));
  await user.selectOptions(add.getByLabelText("Choose machine"), "wsl:Ubuntu");
  await user.type(add.getByLabelText(remotePath), "/srv/typed-path");
  await user.clear(add.getByLabelText("Project name"));
  await user.type(add.getByLabelText("Project name"), "Typed name");
  await user.click(add.getByRole("button", { name: "Add project" }));
  expect(await add.findByRole("alert")).toHaveTextContent("A repository is already registered at this location");
  expect(add.getByLabelText("Project name")).toHaveValue("Typed name");
  expect(add.getByLabelText(remotePath)).toHaveValue("/srv/typed-path");
  expect(add.getByRole("button", { name: "Add project" })).toBeEnabled();
});

it("detach_is_not_unlink", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  api.seed.sessions = [];
  await api.hostSetRepoPath("wsl:Ubuntu", "a-api", "/srv/api");
  const { user } = renderWithApi(<App />, api);
  await openRepository(user);
  const unlink = vi.spyOn(api, "hostSetRepoPath");
  const detach = vi.spyOn(api, "projectDetachRepo");
  await user.click((await copyRow("/srv/api")).getByRole("button", { name: "Unlink copy" }));
  let confirm = within(await screen.findByRole("dialog", { name: "Unlink api?" }));
  expect(confirm.getByText("Ubuntu")).toBeVisible();
  expect(confirm.getByText("/srv/api")).toBeVisible();
  expect(confirm.getByText("Files stay on disk.")).toBeVisible();
  expect(confirm.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.click(confirm.getByRole("button", { name: "Unlink copy" }));
  expect(unlink).toHaveBeenCalledExactlyOnceWith("wsl:Ubuntu", "a-api", null);
  expect(detach).not.toHaveBeenCalled();

  const mobile = within(await screen.findByRole("region", { name: "mobile" }));
  await user.click(mobile.getByRole("button", { name: "Detach repo" }));
  confirm = within(await screen.findByRole("dialog", { name: "Detach mobile?" }));
  expect(confirm.getByText(/C:.*mobile/)).toBeVisible();
  expect(confirm.getByText("Files stay on disk.")).toBeVisible();
  await user.click(confirm.getByRole("button", { name: "Detach repo" }));
  expect(detach).toHaveBeenCalledExactlyOnceWith("a", "a-mobile");
  expect(unlink).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(screen.queryByRole("region", { name: "mobile" })).toBeNull());
  expect(screen.getByRole("region", { name: "api" })).toBeVisible();
});

it("uses one unlink label and explains why the only copy is disabled", async () => {
  const { api, user } = await setup();
  await api.hostSetRepoPath("wsl:Ubuntu", "a-api", "/srv/api");
  await openRepository(user);
  const mixed = within(await screen.findByRole("region", { name: "api" }));
  await mixed.findByText("/srv/api");
  const copies = mixed.getAllByRole("button", { name: "Unlink copy" });
  expect(copies).toHaveLength(2);
  for (const copy of copies) expect(copy).toBeEnabled();
  const mobile = within(screen.getByRole("region", { name: "mobile" }));
  const unlink = mobile.getByRole("button", { name: "Unlink copy" });
  expect(unlink).toBeDisabled();
  expect(unlink).toHaveAttribute("title", "A repository must keep at least one location");
  expect(unlink).toHaveAccessibleDescription("A repository must keep at least one location");
});

it("explains why the only repository cannot be detached", async () => {
  const { user } = await setup();
  const projects = await openRepository(user, "Project B");
  const repo = within(await projects.findByRole("region", { name: "project-b" }));
  const detach = repo.getByRole("button", { name: "Detach repo" });
  expect(detach).toBeDisabled();
  expect(detach).toHaveAttribute("title", "You can only detach the last repository by removing the project");
  expect(detach).toHaveAccessibleDescription("You can only detach the last repository by removing the project");
});

it("shows a new worktree refusal in the detach confirmation", async () => {
  const { api, user } = await setup();
  await openRepository(user);
  const mobile = within(await screen.findByRole("region", { name: "mobile" }));
  const detach = mobile.getByRole("button", { name: "Detach repo" });
  await waitFor(() => expect(detach).toBeEnabled());
  await user.click(detach);
  const confirm = within(screen.getByRole("dialog", { name: "Detach mobile?" }));
  vi.spyOn(api, "projectDetachRepo").mockRejectedValueOnce(new Error("[repository_in_use] A worktree was added"));
  await user.click(confirm.getByRole("button", { name: "Detach repo" }));
  expect(await confirm.findByRole("alert")).toHaveTextContent("A worktree or pending deletion uses this repository");
  expect(api.seed.projects[0]!.repos.some(repo => repo.id === "a-mobile")).toBe(true);
});

it("ignores a late copy path after switching repositories", async () => {
  const { api, user } = await setup();
  await openRepository(user);
  const apiRepo = within(await screen.findByRole("region", { name: "api" }));
  const map = apiRepo.getByRole("button", { name: "Map copy" });
  await waitFor(() => expect(map).toBeEnabled());
  await user.click(map);
  let deliver!: (path: string) => void;
  vi.spyOn(api, "hostRepoPath").mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }));
  await user.selectOptions(screen.getByLabelText("Choose machine"), "ssh:build-box");
  await waitFor(() => expect(deliver).toBeTypeOf("function"));
  await user.click(button("Cancel"));
  const mobile = within(await screen.findByRole("region", { name: "mobile" }));
  await user.click(mobile.getByRole("button", { name: "Map copy" }));
  const path = await screen.findByLabelText(remotePath);
  await waitFor(() => expect(path).toBeEnabled());
  await act(async () => deliver("/stale/api"));
  expect(path).toHaveValue("");
});

it("reopens a remote project offline and manages its existing and attached repo locations", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  api.seed.projects = [];
  api.seed.sessions = [];
  const project = await api.projectAddRemote({ name: "Remote services", path: "/srv/services", host_id: "ssh:build-box" });
  const original = project.repos[0]!;
  await api.hostUpdate("ssh:build-box", { enabled: false });
  const offline = renderWithApi(<App />, api);
  await openRepository(offline.user, "Remote services");
  const location = within((await screen.findByText("/srv/services")).closest<HTMLElement>(".repo-mapping")!);
  expect(location.queryByRole("button", { name: "Edit path" })).toBeNull();
  const lastCopy = location.getByRole("button", { name: "Unlink copy" });
  expect(lastCopy).toBeDisabled();
  expect(lastCopy).toHaveAccessibleDescription("A repository must keep at least one location");
  expect(await api.hostRepoPath("ssh:build-box", original.id)).toBe("/srv/services");
  offline.unmount();

  await api.hostUpdate("ssh:build-box", { enabled: true });
  const { user } = renderWithApi(<App />, api);
  await openRepository(user, "Remote services");
  const services = () => within(screen.getByRole("region", { name: "services" }));
  await user.click(await services().findByRole("button", { name: "Edit path" }));
  const path = await screen.findByDisplayValue("/srv/services");
  await user.type(path, "-new");
  await user.click(button("Save"));
  await services().findByText("/srv/services-new");

  await user.click(button("Attach repo"));
  await user.selectOptions(screen.getByLabelText("Choose machine"), "ssh:build-box");
  await user.type(screen.getByLabelText(remotePath), "/srv/worker");
  await user.click(button("Attach repo"));
  const worker = () => within(screen.getByRole("region", { name: "worker" }));
  await screen.findByRole("region", { name: "worker" });
  await worker().findByText("/srv/worker");
  const second = api.seed.projects[0]!.repos[1]!;
  expect(second.id).not.toBe(original.id);
  expect(second.path).toBeNull();

  api.nextFolder = "C:/work/services";
  api.seed.scans[api.nextFolder] = { kind: "repo", path: api.nextFolder, name: "services",
    repos: [{ name: "services", path: api.nextFolder, default_branch: "main" }] };
  await user.click(services().getByRole("button", { name: "Add Windows copy" }));
  await user.click(button("Choose folder"));
  await user.click(button("Add Windows copy"));
  await services().findByText("C:/work/services");
  expect(api.seed.projects[0]!.repos[0]!.id).toBe(original.id);

  await user.click((await copyRow("/srv/services-new")).getByRole("button", { name: "Unlink copy" }));
  await user.click(within(screen.getByRole("dialog", { name: "Unlink services?" })).getByRole("button", { name: "Unlink copy" }));
  await waitFor(() => expect(services().queryByText("/srv/services-new")).toBeNull());
  await user.click(worker().getByRole("button", { name: "Detach repo" }));
  await user.click(within(screen.getByRole("dialog", { name: "Detach worker?" })).getByRole("button", { name: "Detach repo" }));
  await waitFor(() => expect(screen.queryByRole("region", { name: "worker" })).toBeNull());
  expect(api.seed.projects[0]!.repos.map(repo => repo.id)).toEqual([original.id]);
});
