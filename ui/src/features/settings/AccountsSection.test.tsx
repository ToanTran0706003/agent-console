import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => setLanguage("en"));

// S-AC-1 S-AC-10
it("renders virtual System default first in both provider cards and the exact empty copy", async () => {
  const api = new FakeApi();
  api.seed.accounts = [];
  renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const claude = await screen.findByRole("region", { name: "Claude" });
  const codex = screen.getByRole("region", { name: "Codex" });
  expect(await within(claude).findByRole("button", { name: /System default: ada@example.com/ })).toBeInTheDocument();
  expect(within(codex).getByRole("button", { name: /System default/ })).toBeInTheDocument();
  for (const card of [claude, codex]) {
    expect(within(card).getByRole("button", { name: "Add account" })).toBeInTheDocument();
    expect(within(card).queryByRole("button", { name: "Remove" })).toBeNull();
    expect(within(card).getByText(/No managed .* accounts for Windows/)).toBeInTheDocument();
  }
  expect(screen.queryByRole("button", { name: "Rename" })).toBeNull();
  expect(screen.queryByText("Accounts by provider")).toBeNull();
});

// S-AC-4 S-AC-9 S-AC-10
it("uses email rows with reauthentication on every row and an in-app Remove dialog", async () => {
  const api = new FakeApi();
  api.seed.accounts = [{ id: "work", provider: "claude", label: "work@example.com", config_dir: "D:/work", is_default: true }];
  api.seed.auth["claude|D:/work"] = { state: "logged_in", email: "work@example.com", method: "account", plan: "max" };
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const row = await screen.findByTestId("account-work");
  expect(within(row).getByRole("button", { name: "Sign in again" })).toBeInTheDocument();
  expect(within(row).queryByText("max")).toBeNull();
  await user.click(within(row).getByRole("button", { name: "Remove" }));
  const dialog = await screen.findByRole("dialog", { name: "Remove Claude Account?" });
  expect(api.calls.some(c => c.name === "accountRemove")).toBe(false);
  expect(within(dialog).getByText(/Chat history shared with System default stays/)).toBeInTheDocument();
  await user.click(within(dialog).getByRole("button", { name: "Remove account" }));
  await waitFor(() => expect(screen.queryByTestId("account-work")).toBeNull());
});

// S-AC-3 S-AC-7
it("adds through hidden login and persists only after success; Claude stays unselected", async () => {
  const api = new FakeApi();
  api.seed.accounts = [];
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const card = await screen.findByRole("region", { name: "Claude" });
  await user.click(within(card).getByRole("button", { name: "Add account" }));
  await waitFor(() => expect(api.calls.some(c => c.name === "accountLogin")).toBe(true));
  expect(api.seed.accounts).toHaveLength(0);
  expect(screen.queryByRole("textbox")).toBeNull();
  await act(async () => api.finishLogin({ as: { state: "logged_in", method: "account", email: "new@example.com", plan: null } }));
  await waitFor(() => expect(api.seed.accounts).toHaveLength(1));
  expect(api.seed.accounts[0]).toMatchObject({ label: "new@example.com", is_default: false });
});
