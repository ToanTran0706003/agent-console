import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../test/render";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import App from "./App";

const button = (name: string) => screen.getByRole("button", { name });
async function openMachines(user: ReturnType<typeof renderWithApi>["user"]) {
  await screen.findByRole("navigation", { name: "Destinations" });
  await user.keyboard("{Control>}k{/Control}machines{Enter}");
  await screen.findByRole("dialog", { name: "Machines" });
}

async function setup() {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await openMachines(view.user);
  return view;
}

async function direct() {
  const view = await setup();
  await view.user.click(button("Add SSH host"));
  fireEvent.change(screen.getByLabelText("Host address"), { target: { value: "box.test" } });
  fireEvent.change(screen.getByLabelText("Username"), { target: { value: "dev" } });
  await view.user.click(button("Choose private key…"));
  return view;
}

it("pauses for trust, saves once, and reselects a direct machine", async () => {
  const { user, api } = await direct();
  await user.click(button("Check connection"));
  expect(screen.getByText(/ssh-ed25519.*SHA256:fixture/)).toBeVisible();
  expect(button("Cancel")).toHaveFocus();
  expect(api.calls.filter(c => c.name === "sshCheckStep")).toHaveLength(2);
  await user.click(button("I verified it. Trust this key"));
  expect(screen.getByText("Claude missing")).toBeVisible();
  expect(button("Add machine")).toHaveFocus();
  await user.click(button("Add machine"));
  await screen.findByText("Added dev@box.test");
  expect(button("VS Code")).toBeDisabled();
  expect(api.seed.hosts.filter(h => h.name === "dev@box.test")).toHaveLength(1);
});

it.each(["0", "-1", "3.5", "65536", "2e2"])("rejects port %s before IPC", async port => {
  const { api, user } = await direct();
  fireEvent.change(screen.getByLabelText("Port"), { target: { value: port } });
  await user.click(button("Check connection"));
  expect(screen.getByLabelText("Port")).toHaveFocus();
  expect(api.calls.some(c => c.name === "sshCheckStart")).toBe(false);
});

it.each(["changed","permissions","timeout","agent_disabled","login","agent_stopped","agent_add_failed"] as const)("stops at %s", async problem => {
  const { user, api } = await direct();
  vi.spyOn(api, "sshCheckStep").mockResolvedValue({ kind: "failed", problem, step: "fingerprint", id: "a" });
  await user.click(button("Check connection"));
  expect(screen.getByRole("alert")).toBeVisible();
  expect(api.sshCheckStep).toHaveBeenCalledTimes(1);
  if (problem === "permissions") expect(screen.getByText(/Properties/)).toBeVisible();
  if (problem === "changed") expect(screen.queryByText("Retry")).toBeNull();
  if (problem === "login") expect(screen.getByLabelText("Username")).toHaveFocus();
});

it("cancels an edited check even when start resolves late", async () => {
  const { user, api } = await direct();
  let finish!: () => void;
  vi.spyOn(api, "sshCheckStart").mockImplementation(() => new Promise(resolve => {
    finish = () => resolve({ kind: "next", id: "late", step: "login" });
  }));
  const cancel = vi.spyOn(api, "sshCheckCancel");
  await user.click(button("Check connection"));
  fireEvent.change(screen.getByLabelText("Username"), { target: { value: "other" } });
  finish();
  await waitFor(() => expect(cancel).toHaveBeenCalledWith("late"));
  expect(api.calls.some(c => c.name === "sshCheckStep")).toBe(false);
});

it("requires explicit consent for configured routes", async () => {
  const { user, api } = await setup();
  await user.click(button("Add SSH host"));
  await user.click(screen.getByRole("tab", { name: "From SSH config" }));
  await user.selectOptions(screen.getByLabelText("SSH alias"), "gateway");
  await user.click(button("Check connection"));
  expect(screen.getByText("Not checked")).toBeVisible();
  await user.click(button("Add without checking using the configured SSH route"));
  expect(api.seed.hosts.find(h => h.target === "gateway")?.ssh_checked).toBe(false);
});

it.each([["box.ppk","PuTTY"],["box.ZIP","archive"],["box.pub","valid local"]])("refuses %s", async (path, message) => {
  const { user, api } = await direct();
  vi.spyOn(api,"pickFiles").mockResolvedValue([path]);
  await user.click(button("Choose private key…"));
  expect(screen.getByRole("alert")).toHaveTextContent(message);
  await user.click(button("Retry"));
  expect(api.calls.some(c => c.name === "sshCheckStart")).toBe(false);
});

it("keeps the selection after a cancelled picker, requires opt-in and retries a lost save", async () => {
  const { user, api } = await direct();
  api.sshEncryptedKeys.add("fixture/key");
  vi.spyOn(api,"pickFiles").mockResolvedValue([]);
  await user.click(button("Choose private key…"));
  await user.click(button("Check connection"));
  await user.click(button("I verified it. Trust this key"));
  const remember = screen.getByRole("checkbox");
  expect(remember).not.toBeChecked();
  await user.click(remember);
  const step = vi.spyOn(api,"sshCheckStep");
  await user.click(button("Load key in OpenSSH terminal"));
  expect(step).toHaveBeenCalledWith(expect.any(String),"load_key",true);
  step.mockRejectedValueOnce(new Error());
  await user.click(button("Add machine"));
  expect(screen.getByRole("alert")).toHaveTextContent("Could not save");
  await user.click(button("Retry"));
  expect(screen.getByRole("checkbox")).not.toBeChecked();
});

it("cancels trust on keyboard dismissal without accepting a key", async () => {
  const { user, api } = await direct();
  await user.click(button("Check connection"));
  await user.keyboard("{Escape}");
  await waitFor(() => expect(api.calls.filter(c => c.name === "sshCheckCancel")).toHaveLength(1));
  expect(api.calls.filter(c => c.name === "sshCheckStep")).toHaveLength(2);
});

it("checks a simple alias and opens its preparation report only after a work folder exists", async () => {
  const { user, api } = await setup();
  await user.click(button("Add SSH host"));
  await user.click(screen.getByRole("tab", { name: "From SSH config" }));
  await user.selectOptions(screen.getByLabelText("SSH alias"), "linux-box");
  await user.click(button("Check connection"));
  await user.click(button("I verified it. Trust this key"));
  await user.click(button("Add and open Prepare machine"));
  expect(screen.getByText("Set a work folder first.")).toBeVisible();
  expect(button("Quick shell")).toBeDisabled();
  expect(api.calls.some(c => c.name === "provisionCheck")).toBe(false);
  const probe = vi.spyOn(api,"provisionCheck");
  await user.type(screen.getByLabelText("Work folder"), "/srv/session");
  await user.click(button("Save changes"));
  await waitFor(() => expect(probe).toHaveBeenCalledWith(api.seed.hosts.find(h => h.name === "linux-box")!.id));
});

it("refuses a changed preview key before login and keeps the draft editable", async () => {
  const { api, user } = await direct();
  fireEvent.change(screen.getByLabelText("Host address"), { target: { value: "changed.test" } });
  await user.click(button("Check connection"));
  expect(screen.getByRole("alert").querySelector("svg")).toBeTruthy();
  expect(screen.getByRole("alert").textContent?.match(/Fingerprint changed/g)).toHaveLength(1);
  expect(screen.getByDisplayValue("fixture/key")).toHaveAttribute("readonly");
  expect(screen.getByDisplayValue("fixture/key")).toHaveAttribute("title","fixture/key");
  expect(api.calls.some(c => c.name === "sshCheckStep")).toBe(false);
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Back" }));
  expect(screen.getByLabelText("Username")).toHaveValue("dev");
});

it("editing a checked name cancels its opaque id and requires a new check", async () => {
  const { user, api } = await direct();
  await user.click(button("Check connection"));
  await user.click(button("I verified it. Trust this key"));
  fireEvent.change(screen.getByLabelText("Display name"), { target: { value: "edited" } });
  expect(screen.queryByText("Add machine")).toBeNull();
  expect(api.calls.filter(c => c.name === "sshCheckCancel")).toHaveLength(1);
  await user.click(button("Check connection"));
  await user.click(button("Add machine"));
  expect(api.seed.hosts.some(h => h.name === "edited")).toBe(true);
});

it("recovers a lost save reply through Open and retains the checked machine on reload", async () => {
  const { user, api, unmount } = await direct();
  await user.click(button("Check connection"));
  await user.click(button("I verified it. Trust this key"));
  const save = api.sshCheckStep.bind(api);
  vi.spyOn(api,"sshCheckStep").mockImplementationOnce(async (id, action, remember) => {
    await save(id, action, remember);
    throw new Error("lost reply");
  });
  const add = button("Add machine");
  fireEvent.click(add);
  fireEvent.click(add);
  await screen.findByRole("alert");
  expect(api.sshCheckStep).toHaveBeenCalledTimes(1);
  await user.click(button("Retry"));
  await user.click(button("Open dev@box.test"));
  expect(button("dev@box.test")).toHaveAttribute("aria-pressed","true");
  unmount();
  const reopened = new FakeApi(api.seed);
  const view = renderWithApi(<App />, reopened);
  await openMachines(view.user);
  await view.user.click(button("dev@box.test"));
  expect(button("VS Code")).toBeDisabled();
  expect(reopened.calls.some(c => ["sshCheckStart","sshHostLoadKey","hostPreflight"].includes(c.name))).toBe(false);
  expect(reopened.seed.hosts.filter(h => h.name === "dev@box.test")).toHaveLength(1);
  expect(JSON.stringify(api.calls)).not.toContain("fixture/key");
});

it.each(["ProxyJump","ProxyCommand","HostKeyAlias","Match"])("keeps %s routes unchecked on reopen", async directive => {
  const { user, api, unmount } = await setup();
  api.seed.sshAliases.push(directive);
  api.sshConfiguredRoutes.add(directive);
  await user.click(button("Add SSH host"));
  await user.click(screen.getByRole("tab", {name:"From SSH config"}));
  await user.selectOptions(screen.getByLabelText("SSH alias"), directive);
  await user.click(button("Check connection"));
  await user.click(button("Add without checking using the configured SSH route"));
  unmount();
  const view = renderWithApi(<App />, new FakeApi(api.seed));
  await openMachines(view.user);
  expect(button(directive)).toHaveTextContent("Not checked");
});

it("shows the resolved endpoint before confirming an SSH alias", async () => {
  const { user, api } = await setup();
  await user.click(button("Add SSH host"));
  await user.click(screen.getByRole("tab", { name: "From SSH config" }));
  await user.selectOptions(screen.getByLabelText("SSH alias"), "linux-box");
  expect(screen.getByText(/dev@linux-box:22/)).toBeVisible();
  expect(screen.getByLabelText("Host address")).toHaveValue("linux-box");
  expect(screen.getByLabelText("Username")).toHaveValue("dev");
  expect(screen.getByLabelText("Port")).toHaveValue("22");
  expect(screen.getByDisplayValue("fixture-key")).toBeVisible();
  expect(api.calls.some(c => c.name === "sshCheckStart")).toBe(false);
});


it("disables unsafe, included proxy and already saved hosts", async () => {
  const { api, user } = await setup();
  api.configuredHosts = (["exec", "included_proxy", "direct"] as const).map(route => ({
    route, alias: route, added: route === "direct", address: null, user: null, port: null, key_path: null,
  }));
  await user.click(button("Add SSH host"));
  await user.click(screen.getByRole("tab", { name: "From SSH config" }));
  expect(screen.getByText(/configuration runs commands/)).toBeVisible();
  expect(screen.getByText(/Jump hosts in included files/)).toBeVisible();
  for (const option of screen.getAllByRole("option").slice(1)) expect(option).toBeDisabled();
  expect(api.calls.some(c => c.name === "sshCheckStart")).toBe(false);
});
