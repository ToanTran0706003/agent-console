import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { AccountDialogs } from "./AccountDialogs";

beforeEach(() => setLanguage("en"));

const host = (api = new FakeApi()) => renderWithApi(<AccountDialogs />, api);

// S-AC-3
test("another account: a provider and a label make a login folder of its own, and the sign-in opens for it", async () => {
  const { api, user } = host();
  act(() => useAccounts.getState().openDialog({ kind: "add" }));
  const dialog = await screen.findByRole("dialog", { name: "Sign in with another account" });
  await user.selectOptions(within(dialog).getByLabelText("Provider"), "codex");
  await user.type(within(dialog).getByLabelText("Label"), "Work");
  await user.click(within(dialog).getByRole("button", { name: "Create and sign in" }));
  expect(api.calls).toContainEqual({ name: "accountAddIsolated", args: ["codex", "Work"] });
  const made = api.seed.accounts.find(a => a.label === "Work")!;
  expect(made.config_dir).toMatch(/^C:\\fake\\accounts\\codex-/);
  expect(useAccounts.getState().list.some(a => a.id === made.id)).toBe(true);
  // the dialog gave way to the sign-in of the new account
  const login = await screen.findByRole("dialog", { name: "Log in to Work" });
  expect(login).toBeInTheDocument();
  expect(screen.queryByRole("dialog", { name: "Sign in with another account" })).toBeNull();
  await waitFor(() => expect(api.calls.find(c => c.name === "loginOpen")?.args.slice(0, 2)).toEqual(["codex", made.config_dir]));
});

// S-AC-3
test("a label the provider already has is refused where it is typed, and nothing is made", async () => {
  const { api, user } = host();
  act(() => useAccounts.getState().openDialog({ kind: "add" }));
  const dialog = await screen.findByRole("dialog");
  await user.type(within(dialog).getByLabelText("Label"), "Claude");
  await user.click(within(dialog).getByRole("button", { name: "Create and sign in" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("account label already exists");
  expect(api.calls.some(c => c.name === "loginOpen")).toBe(false);
  expect(useAccounts.getState().dialog).toEqual({ kind: "add" });
});

// S-AC-3
test("the button waits for a label, and Cancel leaves without making anything", async () => {
  const { api, user } = host();
  act(() => useAccounts.getState().openDialog({ kind: "add" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByRole("button", { name: "Create and sign in" })).toBeDisabled();
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(useAccounts.getState().dialog).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.some(c => c.name === "accountAddIsolated")).toBe(false);
});

// S-AC-7
test("closing a sign-in closes its dialog, and the status of that login is read again", async () => {
  const { api, user } = host();
  act(() => useAccounts.getState().openDialog({ kind: "login", provider: "codex", configDir: null, label: "Codex" }));
  const dialog = await screen.findByRole("dialog", { name: "Log in to Codex" });
  await waitFor(() => expect(api.calls.some(c => c.name === "loginOpen")).toBe(true));
  await user.click(within(dialog).getByRole("button", { name: "Cancel sign-in" }));
  expect(useAccounts.getState().dialog).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(api.calls.some(c => c.name === "loginClose")).toBe(true));
});

// S-AC-11
test("the picker is one of the dialogs the host shows", async () => {
  host();
  act(() => useAccounts.getState().openDialog({ kind: "pick", provider: "codex" }));
  expect(await screen.findByRole("dialog", { name: "Switch Codex account" })).toBeInTheDocument();
});

// S-OB-1
test("the welcome flow opens on a first run and not on an install that has been set up", async () => {
  const api = new FakeApi();
  host(api);
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: true }));
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: false }));
  expect(await screen.findByRole("dialog", { name: "Set up your AI accounts" })).toBeInTheDocument();
});

// S-OB-1
test("before the settings are read nothing opens: a missing flag is not a first run", async () => {
  host();
  await act(async () => {});
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-OB-4
test("setup can be asked for again whatever the flag says", async () => {
  const api = new FakeApi();
  host(api);
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: true }));
  act(() => useAccounts.getState().openSetup());
  expect(await screen.findByRole("dialog", { name: "Set up your AI accounts" })).toBeInTheDocument();
});

test("the host reads the accounts once, so the menus and the palette have them", async () => {
  const { api } = host();
  await waitFor(() => expect(useAccounts.getState().loaded).toBe(true));
  expect(api.calls.filter(c => c.name === "accountsList")).toHaveLength(1);
});
