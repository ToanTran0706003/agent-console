import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { BranchPlan } from "../bindings/BranchPlan";
import { expect, it, vi } from "vitest";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

async function setup() {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  await api.hostSetRepoPath("ssh:build-box", "a-api", "/srv/api");
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "New session" }));
  const form = within(screen.getByRole("dialog"));
  await waitFor(() => expect(form.getByRole("option", { name: "build-box" })).toBeEnabled());
  await view.user.selectOptions(form.getByLabelText("Machine"), "ssh:build-box");
  return Object.assign(view, { form });
}

it.each(["Claude", "Codex", "Plain terminal"])("remote_only_never_defaults_local (%s)", async label => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  api.seed.projects[0]!.root_path = null;
  api.seed.projects[0]!.repos.find(repo => repo.id === "a-api")!.path = null;
  api.seed.hostPreflight.codex = "Codex";
  api.seed.hostPreflight.signed_in.codex = true;
  await api.hostSetRepoPath("ssh:build-box", "a-api", "/srv/api");
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "New session" }));
  const form = within(screen.getByRole("dialog"));
  await waitFor(() => expect(form.getByLabelText("Machine")).toHaveValue("ssh:build-box"));
  expect(form.getByRole("option", { name: api.seed.hosts.find(host => host.kind === "local")!.name })).toBeDisabled();
  await user.click(form.getByRole("radio", { name: label }));
  await user.click(await form.findByRole("button", { name: "Create session" }));
  await waitFor(() => expect(api.calls.find(call => call.name === "sessionCreate")?.args[0]).toMatchObject({
    host_id: "ssh:build-box", repo_id: "a-api", mode: "terminal",
    agent: label === "Plain terminal" ? "blank" : label.toLowerCase(),
  }));
  expect(api.seed.sessions.at(-1)?.cwd).toMatch(/^\/.*\/ac-wt-/);
  expect(api.calls.some(call => call.name === "repoBranches" && !call.args[1])).toBe(false);
});

it("renamed_checkout_blocks_start and offers repair on the same machine", async () => {
  const { api, user, form } = await setup();
  api.failNext("sessionCreate", "[remote_repository_invalid] the mapped checkout has moved");
  const sessions = api.seed.sessions.length;
  await user.click(await form.findByRole("button", { name: "Create session" }));
  expect(api.seed.sessions).toHaveLength(sessions);
  const repair = await form.findByRole("button", { name: "Repair repository path" });
  const blocked = form.getByRole("button", { name: "Create session" });
  expect(blocked).toBeDisabled();
  expect(blocked).toHaveAccessibleDescription("Choose the root of a Git repo with commits and a valid default branch");
  await user.click(repair);
  const path = form.getByLabelText("Repository path on this machine");
  await user.clear(path);
  await user.type(path, "/srv/renamed-api");
  await user.click(form.getByRole("button", { name: "Save" }));
  await form.findByRole("button", { name: "Create session" });
  expect(await api.hostRepoPath("ssh:build-box", "a-api")).toBe("/srv/renamed-api");
  expect(form.getByLabelText("Machine")).toHaveValue("ssh:build-box");
  await user.click(await form.findByRole("button", { name: "Create session" }));
  await waitFor(() => expect(api.seed.sessions).toHaveLength(sessions + 1));
  expect(api.seed.sessions.at(-1)?.host_id).toBe("ssh:build-box");
});

it("disables Create with the machine error until Retry validates the same location", async () => {
  const { api, user, form } = await setup();
  const submit = form.getByRole("button", { name: "Create session" });
  await waitFor(() => expect(submit).toBeEnabled());
  api.failNext("hostPreflight", "[host_unreachable] fixture unavailable");
  await user.click(submit);
  expect(await form.findByRole("alert")).toHaveTextContent("Machine unavailable.");
  expect(submit).toBeDisabled();
  expect(submit).toHaveAccessibleDescription("Machine unavailable.");
  fireEvent.keyDown(form.getByLabelText("Session name"), { key: "Enter", ctrlKey: true });
  expect(api.calls.filter(call => call.name === "hostPreflight")).toHaveLength(1);

  let finish!: (check: typeof api.seed.hostPreflight) => void;
  const check = vi.spyOn(api, "hostPreflight").mockImplementationOnce(() =>
    new Promise(resolve => { finish = resolve; }));
  await user.click(form.getByRole("button", { name: "Retry" }));
  expect(check).toHaveBeenCalledWith("ssh:build-box");
  expect(submit).toBeDisabled();
  expect(submit).toHaveAccessibleDescription("Machine unavailable.");
  await act(async () => finish(api.seed.hostPreflight));
  await waitFor(() => expect(submit).toBeEnabled());
  expect(submit).not.toHaveAccessibleDescription();
  expect(api.calls.some(call => call.name === "sessionCreate")).toBe(false);
});

it("disables a stopped WSL location and lets the user select it once running", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  const host = api.seed.hosts.find(machine => machine.kind === "wsl")!;
  await api.hostSetRepoPath(host.id, "a-api", "/srv/api");
  const reading = { hostId: host.id, cpuPct: null, freeRamMb: null, freeDiskGb: null, suggested: false };
  api.seed.placement = [{ ...reading, blocked: "stopped" }];
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "New session" }));
  const form = within(screen.getByRole("dialog"));
  const option = await form.findByRole("option", { name: host.name });
  await waitFor(() => expect(option).toBeDisabled());
  expect(api.calls.some(call => call.name === "hostPreflight")).toBe(false);
  api.seed.placement = [{ ...reading, blocked: null }];
  await user.click(form.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(option).toBeEnabled());
  await user.selectOptions(form.getByLabelText("Machine"), host.id);
  await user.click(form.getByRole("radio", { name: "Plain terminal" }));
  await user.click(await form.findByRole("button", { name: "Create session" }));
  await waitFor(() => expect(api.calls.find(call => call.name === "sessionCreate")?.args[0]).toMatchObject({ host_id: host.id }));
});

it("requires a location for a mixed repo and drops a delayed preview after switching machines", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  await api.hostSetRepoPath("ssh:build-box", "a-api", "/srv/api");
  let finishPreview!: (plan: BranchPlan) => void;
  let finishCheckout!: (plan: null) => void;
  const preview = vi.spyOn(api, "sessionBranchPlan").mockImplementationOnce(() =>
    new Promise(resolve => { finishPreview = resolve; }))
    .mockImplementationOnce(() => new Promise(resolve => { finishCheckout = resolve; }));
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "New session" }));
  const form = within(screen.getByRole("dialog"));
  await waitFor(() => expect(form.getByRole("option", { name: "build-box" })).toBeEnabled());
  expect(form.getByLabelText("Machine")).toHaveValue("");
  expect(form.getByRole("button", { name: "Create session" })).toBeDisabled();
  await user.selectOptions(form.getByLabelText("Machine"), "local");
  await user.type(form.getByLabelText("Branch"), "local-release");
  await waitFor(() => expect(preview).toHaveBeenCalledWith(expect.objectContaining({ host_id: "local", branch: "local-release" })));
  await user.selectOptions(form.getByLabelText("Machine"), "ssh:build-box");
  await act(async () => finishPreview({ branch: "local-release", exists: true, checked_out_at: "C:/old", free_name: "local-release-2", local_branch: null }));
  expect(form.getByLabelText("Branch")).toHaveValue("");
  expect(form.queryByText(/C:\/old/)).toBeNull();
  const submit = form.getByRole("button", { name: "Create session" });
  expect(submit).toBeDisabled();
  expect(submit).toHaveAccessibleDescription("Loading…");
  await act(async () => finishCheckout(null));
  expect(submit).toBeEnabled();
});

it("keeps a folder project on this computer", async () => {
  const api = previewFake("projects-folder");
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "New session" }));
  const form = within(screen.getByRole("dialog"));
  expect(form.getByLabelText("Machine")).toHaveValue("local");
  await user.click(form.getByRole("radio", { name: "Plain terminal" }));
  await user.click(form.getByRole("button", { name: "Create session" }));
  await waitFor(() => expect(api.calls.find(call => call.name === "sessionCreate")?.args[0]).toMatchObject({ host_id: "local", repo_id: null }));
  expect(api.seed.sessions.at(-1)?.cwd).toBe(api.seed.projects[0]?.root_path);
  expect(api.calls.some(call => call.name === "hostPreflight")).toBe(false);
});

it("labels the generated branch preview", async () => {
  const { user, form } = await setup();
  await user.type(form.getByLabelText("Session name"), "orders");
  expect(await form.findByText("Branch to create: demo/orders")).toBeVisible();
});

it.each(["Claude", "Codex", "Plain terminal"])("creates %s on the selected SSH machine with a preview and one durable owner", async label => {
  const { api, user, form } = await setup();
  api.seed.hostPreflight.codex = "Codex";
  api.seed.hostPreflight.signed_in.codex = true;
  if (label === "Plain terminal") api.seed.hostPreflight.signed_in = { claude: false, codex: false };
  await user.click(form.getByRole("radio", { name: label }));
  await user.type(form.getByLabelText("Session name"), "Independent");
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionBranchPlan")).toBe(true));
  const submit = form.getByRole("button", { name: "Create session" });
  await waitFor(() => expect(submit).toBeEnabled());
  fireEvent.click(submit);
  fireEvent.click(submit);
  await screen.findByRole("tab", { name: "Independent" });
  const calls = api.calls.filter(c => c.name === "sessionCreate");
  expect(calls).toHaveLength(1);
  expect(calls[0]!.args[0]).toMatchObject({ host_id: "ssh:build-box", repo_id: "a-api", mode: "terminal",
    agent: label === "Plain terminal" ? "blank" : label.toLowerCase() });
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  expect(api.calls.some(c => ["termOpen", "hostQuickTerminal", "authStatus"].includes(c.name))).toBe(false);
});

it("refuses a missing provider, unknown login and missing tmux, and abandons delayed checks on dismissal", async () => {
  const { api, user, form } = await setup();
  await user.click(form.getByRole("radio", { name: "Codex" }));
  const submit = form.getByRole("button", { name: "Create session" });
  await waitFor(() => expect(submit).toBeEnabled());
  await user.click(submit);
  await form.findByRole("alert");
  api.seed.hostPreflight.codex = "Codex";
  await user.click(submit);
  expect(form.getByRole("alert")).toHaveTextContent(/Codex/i);
  api.seed.hostPreflight.ok = false;
  api.seed.hostPreflight.reason = "no_tmux";
  await user.click(form.getByRole("radio", { name: "Plain terminal" }));
  await user.click(submit);
  expect(form.getByRole("alert")).toHaveTextContent(/tmux/i);
  let release!: () => void;
  vi.spyOn(api, "hostPreflight").mockImplementation(() => new Promise(resolve => {
    release = () => resolve(Object.assign({}, api.seed.hostPreflight, { ok: true }));
  }));
  await user.click(form.getByRole("button", { name: "Retry" }));
  await user.click(form.getByRole("button", { name: "Cancel" }));
  release();
  await Promise.resolve();
  expect(api.calls.some(c => c.name === "sessionCreate")).toBe(false);
});

it("rechecks an occupied branch and lets the user join its worktree without creating another branch", async () => {
  const { api, user, form } = await setup();
  await user.type(await form.findByLabelText("Branch"), "release");
  const check = vi.spyOn(api, "sessionBranchPlan").mockResolvedValue({ branch: "release", exists: true,
    checked_out_at: "/srv/work/release", free_name: "release-2", local_branch: null });
  expect(await form.findByRole("alert")).toHaveTextContent("/srv/work/release");
  expect(form.getByRole("button", { name: "Create session" })).toBeDisabled();
  await user.click(form.getByRole("checkbox"));
  await user.click(form.getByRole("button", { name: "Create session" }));
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionCreate")).toBe(true));
  expect(check).toHaveBeenCalledTimes(2);
  expect(api.calls.find(c => c.name === "sessionCreate")!.args[0]).toMatchObject({ branch: "release-2" });
  const first = api.seed.sessions.at(-1)!;
  await user.click(screen.getByRole("button", { name: "New session" }));
  const again = within(screen.getByRole("dialog"));
  await user.selectOptions(await again.findByLabelText("Worktree"), first.worktree!.id);
  expect(again.queryByLabelText("Branch")).toBeNull();
  await user.click(again.getByRole("button", { name: "Create session" }));
  await waitFor(() => expect(api.calls.filter(c => c.name === "sessionCreate")).toHaveLength(2));
  expect(api.calls.filter(c => c.name === "sessionCreate")[1]!.args[0]).toMatchObject({ worktree_id: first.worktree!.id, branch: null });
});
