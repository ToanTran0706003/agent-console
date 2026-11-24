import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { useAccounts } from "../../state/accounts";
import { renderWithApi } from "../../test/render";
import { StatusBar } from "./StatusBar";

beforeEach(() => setLanguage("en"));
function profiles() {
  const api = new FakeApi();
  api.seed.accounts.push({ id: "work", provider: "claude", label: "work@example.com", config_dir: "D:/work", is_default: false });
  api.seed.auth["claude|D:/work"] = { state: "logged_in", method: "account", email: "work@example.com", plan: null };
  return api;
}

// S-AC-11
test("chip switches immediately, including System default, without a picker", async () => {
  const { api, user } = renderWithApi(<StatusBar />, profiles());
  await user.click(await screen.findByRole("button", { name: /Open Claude details/ }));
  const menu = await screen.findByRole("menu");
  expect(await within(menu).findByRole("menuitemradio", { name: /System default/ })).toHaveAttribute("aria-checked", "true");
  await user.click(await within(menu).findByRole("menuitemradio", { name: "work@example.com" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "accountSelect", args: ["claude", "work"] }));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(within(menu).getByRole("menuitemradio", { name: /work@example.com/ })).toHaveAttribute("aria-checked", "true"));
  await user.click(within(menu).getByRole("menuitemradio", { name: "System default" }));
  await waitFor(() => expect(api.seed.accounts.every(a => !a.is_default)).toBe(true));
});

// S-GL-13
test.each([
  ["[internal] select failed", "Claude account update failed."],
  ["[account_provider_mismatch] the account belongs to another provider", "This account uses a different provider"],
])("shows and copies the account switch title for %s", async (diagnostic, title) => {
  const { api, user } = renderWithApi(<StatusBar />, profiles());
  await user.click(await screen.findByRole("button", { name: /Open Claude details/ }));
  const menu = await screen.findByRole("menu");
  api.failNext("accountSelect", diagnostic);
  await user.click(await within(menu).findByRole("menuitemradio", { name: "work@example.com" }));
  const alert = await within(menu).findByRole("alert");
  expect(alert.querySelector("strong")?.textContent).toBe(title);
  await user.click(within(alert).getByRole("button", { name: "Copy details" }));
  expect(await navigator.clipboard.readText()).toBe(`${title}\n\n${diagnostic}`);
});

// S-AC-11
test.each(["claude", "codex"] as const)("Manage Accounts deep-links to %s", async provider => {
  const { user } = renderWithApi(<StatusBar />, profiles());
  await user.click(await screen.findByRole("button", { name: new RegExp(provider, "i") }));
  await user.click(await screen.findByRole("menuitem", { name: provider === "claude" ? "Manage Accounts…" : "Add another account…" }));
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "accounts" });
  expect(useAccounts.getState().targetProvider).toBe(provider);
});

// S-AC-11
test("signed-out Claude appears in its own group with inline Sign in", async () => {
  const api = profiles();
  delete api.seed.auth["claude|D:/work"];
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /Open Claude details/ }));
  expect(await screen.findByText("Signed out")).toBeInTheDocument();
  expect(screen.queryByRole("menuitemradio", { name: "work@example.com" })).toBeNull();
  await user.click(screen.getByRole("menuitem", { name: "Sign in" }));
  expect(api.calls.find(c => c.name === "accountLogin")?.args.slice(0, 2)).toEqual(["claude", "work"]);
});
