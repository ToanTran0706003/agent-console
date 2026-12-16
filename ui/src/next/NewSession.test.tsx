import { fireEvent, screen, waitFor, within } from "@testing-library/react";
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
  await view.user.selectOptions(form.getByLabelText("Machine"), "ssh:build-box");
  return Object.assign(view, { form });
}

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
  await user.click(submit);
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
