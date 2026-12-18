import { screen, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { renderWithApi } from "../test/render";
import { previewFake } from "../ipc/preview";
import App from "./App";

const button = (name: string) => screen.getByRole("button", { name });
async function setup(api = previewFake("machines")) {
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Destinations" });
  await view.user.keyboard("{Control>}k{/Control}machines{Enter}");
  await screen.findByRole("dialog", { name: "Machines" });
  return view;
}

it("opens direct enrollment without connecting or requesting a secret", async () => {
  const { api, user } = await setup();
  await user.click(button("Add SSH host"));
  expect(screen.getByLabelText("Port")).toHaveValue("22");
  expect(document.querySelector("input[type=password]")).toBeNull();
  expect(api.calls.some(c => c.name === "sshCheckStart")).toBe(false);
  await user.keyboard("{Escape}");
  expect(button("Add SSH host")).toBeVisible();
});


it("edits the selected host and requires explicit removal", async () => {
  const { user, api } = await setup();
  await user.click(button("build-box"));
  const root = screen.getByLabelText("Work folder");
  await user.clear(root);
  await user.type(root,"/srv/tree");
  await user.click(button("Save changes"));
  expect(api.seed.hosts.find(h => h.name === "build-box")?.work_root).toBe("/srv/tree");
  await user.click(button("Remove host"));
  expect(button("Cancel")).toHaveFocus();
  await user.click(button("Cancel"));
  expect(api.calls.some(c => c.name === "hostRemove")).toBe(false);
  await user.click(button("Remove host"));
  await user.click(button("Remove host"));
  expect(screen.queryByRole("button", { name: "build-box" })).toBeNull();
});

it("keeps the repo copy when saving machine settings and confirms unlink separately", async () => {
  const { user, api } = await setup();
  await api.hostSetRepoPath("ssh:build-box", "a-api", "/srv/api");
  await user.click(button("build-box"));
  await user.selectOptions(screen.getByLabelText("Repository"), "a-api");
  const path = await screen.findByDisplayValue("/srv/api");
  await user.clear(path);
  await user.click(button("Save changes"));
  expect(await api.hostRepoPath("ssh:build-box", "a-api")).toBe("/srv/api");
  await user.click(button("Unlink copy"));
  const confirm = within(screen.getByRole("dialog", { name: "Unlink api?" }));
  expect(confirm.getByText("build-box")).toBeVisible();
  expect(confirm.getByText("/srv/api")).toBeVisible();
  await user.click(confirm.getByRole("button", { name: "Unlink copy" }));
  expect(await api.hostRepoPath("ssh:build-box", "a-api")).toBeNull();
});

it("explains why a machine cannot unlink the only copy", async () => {
  const api = previewFake("machines");
  api.seed.projects[0]!.repos[0]!.path = null;
  await api.hostSetRepoPath("ssh:build-box", "a-api", "/srv/api");
  const { user } = await setup(api);
  await user.click(button("build-box"));
  await user.selectOptions(screen.getByLabelText("Repository"), "a-api");
  const unlink = await screen.findByRole("button", { name: "Unlink copy" });
  await waitFor(() => expect(unlink).toHaveAccessibleDescription("A repository must keep at least one location"));
  expect(unlink).toBeDisabled();
});

it("filters machines and groups all actions with their selected host", async () => {
  const { user } = await setup();
  const search = screen.getByRole("searchbox", { name: "Find machine" });
  await user.type(search, "BUILD");
  expect(screen.queryByRole("button", { name: "Ubuntu" })).toBeNull();
  await user.click(button("build-box"));
  const head = button("Quick shell").closest("header");
  expect(head).toContainElement(button("VS Code"));
  expect(head).toContainElement(button("Refresh readiness"));
  expect(head).toContainElement(button("Prepare machine"));
  expect(button("build-box").querySelector("svg")).toBeTruthy();
  expect(button("build-box").querySelector("[data-health]")).toBeTruthy();
  await user.click(button("Refresh readiness"));
  expect(screen.getByText("Signed in").closest("[data-health]")).toHaveAttribute("data-health","ready");
  await user.clear(search);
  await user.type(search, "no-such-machine");
  expect(screen.getByText("No machines found.")).toBeVisible();
});

it("asks before a sign-in check could start WSL", async () => {
  const { user, api } = await setup();
  await user.click(button("Ubuntu"));
  await user.click(button("Check sign-in"));
  expect(api.calls.some(c => c.name === "hostSignIns")).toBe(false);
  await user.click(button("Start and check"));
  expect(api.calls.filter(c => c.name === "hostSignIns")).toHaveLength(1);
  expect(within(screen.getByRole("dialog", { name: "Machines" })).getAllByRole("time")).toHaveLength(2);
});


it("checks SSH only on request and clears identities when switching machines", async () => {
  const { user, api } = await setup();
  api.machineLogins = [
    { provider: "claude", checked_at: "2026-12-16T04:00:00Z", problem: null,
      status: { state: "logged_in", method: "account", email: "Remote demo", organization: "Team", plan: null } },
    { provider: "codex", checked_at: "2026-12-16T04:00:05Z", problem: "missing_cli",
      status: { state: "unknown", method: null, email: null, plan: null } },
  ];
  await user.click(button("build-box"));
  expect(api.calls.some(c => c.name === "hostSignIns")).toBe(false);
  await user.click(button("Check sign-in"));
  expect(api.calls.find(c => c.name === "hostSignIns")?.args).toEqual(["ssh:build-box"]);
  expect(screen.getByText("Remote demo · Team")).toBeVisible();
  expect(screen.getByText("CLI not found on the login shell PATH")).toBeVisible();
  expect(within(screen.getByRole("dialog", { name: "Machines" })).getAllByRole("time").map(n => n.getAttribute("datetime"))).toEqual(api.machineLogins.map(r => r.checked_at));
  await user.click(button("Ubuntu"));
  expect(screen.queryByText(/Remote demo/)).toBeNull();
});
