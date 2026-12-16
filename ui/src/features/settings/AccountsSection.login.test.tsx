import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useAccounts } from "../../state/accounts";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "../../next/Settings";

beforeEach(() => setLanguage("en"));
const identity = { state: "logged_in", method: "account", email: "new@example.com", plan: null } as const;

// S-AC-3 S-AC-7
it("Codex login shows the link notice and selects only after login succeeds", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const card = await screen.findByRole("region", { name: "Codex" });
  await user.click(within(card).getByRole("button", { name: "Add account" }));
  expect(await within(card).findByText(/Codex opened this sign-in link in your browser/)).toBeInTheDocument();
  expect(within(card).getByRole("button", { name: "Copy link" })).toBeInTheDocument();
  await user.click(within(card).getByRole("button", { name: "Open" }));
  expect(api.calls.find(c => c.name === "openLoginUrl")?.args[0]).toEqual(expect.stringContaining("https://auth.openai.com/oauth/authorize"));
  expect(api.seed.accounts).toHaveLength(0);
  await act(async () => api.finishLogin({ as: identity }));
  await waitFor(() => expect(api.seed.accounts[0]?.is_default).toBe(true));
});

// S-AC-7: the Claude sign-in shows its link with Copy link and Open as soon as the CLI prints it, and a Paste code field
// whose code, trimmed, goes to the running sign-in. Codex has the link and no code field.
it("the_claude_sign_in_shows_the_link_and_a_paste_code_field", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const card = await screen.findByRole("region", { name: "Claude" });
  await user.click(within(card).getByRole("button", { name: "Add account" }));
  expect(await within(card).findByText(/Claude opened this sign-in link in your browser/)).toBeInTheDocument();
  expect(within(card).getByRole("button", { name: "Copy link" })).toBeInTheDocument();
  await user.click(within(card).getByRole("button", { name: "Open" }));
  expect(api.calls.find(c => c.name === "openLoginUrl")?.args[0]).toEqual(expect.stringMatching(/^https:\/\/claude\.ai\/oauth\/authorize\?/));
  const field = within(card).getByRole("textbox", { name: "Paste code" });
  expect(field).toHaveAccessibleDescription("If the browser shows a code instead of returning here, paste it here.");
  const send = within(card).getByRole("button", { name: "Continue" });
  expect(send).toBeDisabled();
  await user.type(field, " pasted-code ");
  await user.click(send);
  const requestId = useAccounts.getState().pending.claude?.requestId;
  expect(api.calls.filter(c => c.name === "accountLoginCode").map(c => c.args)).toEqual([[requestId, "pasted-code"]]);
  await act(async () => api.finishLogin({ as: identity }));
  await waitFor(() => expect(within(card).queryByRole("textbox", { name: "Paste code" })).toBeNull());
  const codex = screen.getByRole("region", { name: "Codex" });
  await user.click(within(codex).getByRole("button", { name: "Add account" }));
  expect(await within(codex).findByText(/Codex opened this sign-in link in your browser/)).toBeInTheDocument();
  expect(within(codex).queryByRole("textbox", { name: "Paste code" })).toBeNull();
});

// S-AC-7
it("Cancel leaves no account and no error; failed login leaves no account and shows the provider error", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const card = await screen.findByRole("region", { name: "Claude" });
  await user.click(within(card).getByRole("button", { name: "Add account" }));
  await user.click(await within(card).findByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(useAccounts.getState().pending.claude).toBeUndefined());
  expect(api.seed.accounts).toHaveLength(0);
  expect(within(card).queryByRole("alert")).toBeNull();
  await user.click(within(card).getByRole("button", { name: "Add account" }));
  await act(async () => api.finishLogin({ code: 1 }));
  const alert = await within(card).findByRole("alert");
  expect(alert.querySelector("strong")?.textContent).toBe("Claude account update failed.");
  expect(api.seed.accounts).toHaveLength(0);
});

// S-GL-13
it("shows and copies only the specific account mismatch title in settings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const card = await screen.findByRole("region", { name: "Claude" });
  const diagnostic = "[account_provider_mismatch] the account belongs to another provider";
  api.failNext("accountSelect", diagnostic);
  await user.click(within(card).getByRole("button", { name: /^System default/ }));
  const alert = await within(card).findByRole("alert");
  const title = "This account uses a different provider";
  expect(alert.querySelector("strong")?.textContent).toBe(title);
  await user.click(within(alert).getByRole("button", { name: "Copy details" }));
  expect(await navigator.clipboard.readText()).toBe(`${title}\n\n${diagnostic}`);
});

// S-AC-4 S-AC-10
it("signed-out Claude cannot be selected, but Sign in again as the same person signs it in, in its original folder", async () => {
  const api = new FakeApi();
  api.seed.accounts = [{ id: "work", provider: "claude", label: "old@example.com", config_dir: "D:/work", is_default: false }];
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const row = await screen.findByTestId("account-work");
  expect(await within(row).findByText("Sign in again to use this account")).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: /old@example.com/ })).toBeDisabled();
  await user.click(within(row).getByRole("button", { name: "Sign in again" }));
  expect(api.calls.find(c => c.name === "accountLogin")?.args.slice(0, 2)).toEqual(["claude", "work"]);
  await act(async () => api.finishLogin({ as: { ...identity, email: "Old@example.com" } }));
  await waitFor(() => expect(within(row).queryByText("Sign in again to use this account")).toBeNull());
  expect(within(row).getByRole("button", { name: /Old@example.com/ })).toBeEnabled();
  expect(api.seed.accounts[0]?.config_dir).toBe("D:/work");
  expect(api.seed.accounts).toHaveLength(1);
});

// S-OB-4
it("Run setup again is still available, including through search", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "setup");
  await user.click(await screen.findByRole("option", { name: /First-run setup/ }));
  await user.click(await screen.findByRole("button", { name: "Run setup again" }));
  expect(useAccounts.getState().setupOpen).toBe(true);
});

// S-AC-10
it("an active Codex login missing credentials has the provider warning and re-auth badge", async () => {
  const api = new FakeApi();
  api.seed.accounts = [{ id: "codex-work", provider: "codex", label: "work@example.com", config_dir: "D:/codex-work", is_default: true }];
  renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const row = await screen.findByTestId("account-codex-work");
  expect(await within(row).findByText("Needs re-auth")).toBeInTheDocument();
  expect(screen.getByText("Codex reported that the active account needs a fresh sign-in. Re-authenticate it before starting new Codex sessions.")).toBeInTheDocument();
});
