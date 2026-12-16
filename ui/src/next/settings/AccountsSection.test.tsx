import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useAccounts } from "../../state/accounts";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import accountsCss from "../../features/accounts/accounts.css?raw";
import { SettingsPage } from "../Settings";

beforeEach(() => setLanguage("en"));

// S-SE-2 S-AC-10
it("accounts_jump_scrolls_only_the_settings_pane", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const provider = await screen.findByRole("region", { name: "Codex" });
  const content = container.querySelector<HTMLElement>(".settings-content")!;
  const originalScroll = Element.prototype.scrollIntoView;
  const documentRoot = document.documentElement;
  const originalTop = documentRoot.scrollTop;
  const scroll = vi.fn(() => {
    container.scrollTop = 90;
    documentRoot.scrollTop = 90;
  });
  Element.prototype.scrollIntoView = scroll;
  const contentRect = vi.spyOn(content, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 100, 800, 400));
  const providerRect = vi.spyOn(provider, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 520, 800, 200));
  // Match the pane-only jump to Accounts, which resets the content scroll to the top.
  Object.defineProperty(content, "scrollTo", { value: () => { content.scrollTop = 0; } });
  try {
    act(() => {
      useAccounts.setState({ targetProvider: "codex" });
      useUi.getState().openSettings("accounts");
    });
    expect(container.scrollTop).toBe(0);
    expect(documentRoot.scrollTop).toBe(0);
    await waitFor(() => expect(content.scrollTop).toBe(420));
    expect(scroll).not.toHaveBeenCalled();
  } finally {
    Element.prototype.scrollIntoView = originalScroll;
    documentRoot.scrollTop = originalTop;
    contentRect.mockRestore();
    providerRect.mockRestore();
  }
});

// S-AC-1 S-AC-10
it("renders virtual System default first in both provider cards without an extra empty-state paragraph (CEO 02:04)", async () => {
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
    expect(within(card).queryByText(/No managed .* accounts for Windows/)).toBeNull();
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
  // no folder or e-mail to type: the one field is the code Claude's page may show (S-AC-7)
  expect(screen.queryAllByRole("textbox").map(field => field.getAttribute("aria-label"))).toEqual(["Paste code"]);
  await act(async () => api.finishLogin({ as: { state: "logged_in", method: "account", email: "new@example.com", plan: null } }));
  await waitFor(() => expect(api.seed.accounts).toHaveLength(1));
  expect(api.seed.accounts[0]).toMatchObject({ label: "new@example.com", is_default: false });
});

// S-AC-13
it("syncs on opening Accounts, shows the linked origin and safe Remove copy, and can disable import", async () => {
  const api = new FakeApi();
  api.orcaImport = { detected: true, claude: 1, codex: 0 };
  api.seed.accounts = [{ id: "linked", provider: "claude", label: "linked@example.com", config_dir: "D:/orca/claude", is_default: true, source: "orca", external_id: "external" }];
  api.seed.auth["claude|D:/orca/claude"] = { state: "logged_in", email: "linked@example.com", method: "account", plan: null };
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const toggle = await screen.findByRole("switch", { name: "Use accounts already signed in on this computer" });
  expect(toggle).toBeChecked();
  expect(screen.getByText("Found 1 Claude and 0 Codex accounts already signed in on this computer; they are used without signing in again.")).toBeInTheDocument();
  expect(api.calls.some(c => c.name === "syncOrcaAccounts")).toBe(true);
  const row = await screen.findByTestId("account-linked");
  expect(within(row).getByText("Linked")).toHaveClass("badge");
  await user.click(within(row).getByRole("button", { name: "Remove" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText("Remove it from Termplex. Its sign-in folder stays where it is, untouched.")).toBeInTheDocument();
  expect(within(dialog).queryByText(/deletes/)).toBeNull();
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await user.click(toggle);
  await waitFor(() => expect(toggle).not.toBeChecked());
  expect(api.seed.settings.orca_import_enabled).toBe(false);
  await waitFor(() => expect(screen.queryByTestId("account-linked")).toBeNull());
});

// S-AC-13, M20-T18: "Linked" is a status beside real buttons, so it is plain text and never a filled chip.
it("account_link_status_is_not_a_button: the Linked mark is plain status text and the real actions stay buttons", async () => {
  const api = new FakeApi();
  api.orcaImport = { detected: true, claude: 1, codex: 0 };
  api.seed.accounts = [{ id: "linked", provider: "claude", label: "linked@example.com", config_dir: "D:/linked/claude", is_default: true, source: "orca", external_id: "external" }];
  api.seed.auth["claude|D:/linked/claude"] = { state: "logged_in", email: "linked@example.com", method: "account", plan: null };
  renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const row = await screen.findByTestId("account-linked");
  const mark = within(row).getByText("Linked");
  expect(mark).toHaveClass("account-linked");
  expect(mark).not.toHaveClass("badge-secondary");
  expect(mark.closest("button")).toBeNull();
  expect(mark).not.toHaveAttribute("role");
  expect(mark).not.toHaveAttribute("tabindex");
  expect(within(row).queryByRole("button", { name: "Linked" })).toBeNull();
  // The three real actions are unchanged: choose the account, sign in again, remove.
  expect(within(row).getAllByRole("button").map(b => b.getAttribute("aria-label") ?? "select")).toEqual(["select", "Sign in again", "Remove"]);
  // No fill, no border, no pointer: nothing about it invites a click.
  const rule = /\.account-linked\s*\{([^}]*)\}/.exec(accountsCss)?.[1] ?? "";
  expect(rule).not.toMatch(/background|border|box-shadow|cursor/);
});

// S-AC-13
it("hides the import toggle when Orca is absent and interpolates the app name", async () => {
  renderWithApi(<SettingsPage initialSection="accounts" />, new FakeApi());
  await screen.findByRole("region", { name: "Claude" });
  expect(screen.queryByRole("switch", { name: "Use accounts already signed in on this computer" })).toBeNull();
  expect(screen.getByText("Optional. Add accounts to switch quickly between Claude logins.")).toBeInTheDocument();
  expect(screen.getByText("Optional. Add accounts to switch quickly between Codex logins.")).toBeInTheDocument();
  expect(screen.queryByText(/\{app\}/)).toBeNull();
});

// S-AC-16: Settings › Accounts › Claude has the row that chooses what a switch does to running Claude terminals: Ask (the
// default), Restart or Keep, saved as the accounts block. Codex has no such row.
it("settings_accounts_running_switch_row", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const claude = await screen.findByRole("region", { name: "Claude" });
  const choice = await within(claude).findByRole("radiogroup", { name: "When you switch accounts, running Claude terminals" });
  expect(within(choice).getAllByRole("radio").map(radio => [radio.textContent, radio.getAttribute("aria-checked")])).toEqual([
    ["Ask", "true"], ["Restart", "false"], ["Keep", "false"],
  ]);
  expect(choice.closest("[data-settings-row]")!.querySelector(".settings-description")).toHaveTextContent("Restart continues each terminal's conversation on the new account.");
  await user.click(within(choice).getByRole("radio", { name: "Restart" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ accounts: { running_claude: "restart" } }] });
  await waitFor(() => expect(within(choice).getByRole("radio", { name: "Restart" })).toHaveAttribute("aria-checked", "true"));
  expect(within(screen.getByRole("region", { name: "Codex" })).queryByRole("radiogroup")).toBeNull();
});

// S-AC-17: an API key in Termplex's own environment overrides System default's Claude login, so Settings › Accounts ›
// Claude names it (never its value). Managed accounts do not use it. Codex shows nothing.
it("settings_warns_about_an_inherited_api_key", async () => {
  const api = new FakeApi();
  api.envWarning = ["ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN"];
  renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const claude = await screen.findByRole("region", { name: "Claude" });
  const warnings = await within(claude).findAllByText(/is set in Termplex's environment/);
  expect(warnings.map(w => w.textContent)).toEqual([
    "ANTHROPIC_API_KEY is set in Termplex's environment. It overrides System default's Claude login; managed accounts do not use it.",
    "CLAUDE_CODE_OAUTH_TOKEN is set in Termplex's environment. It overrides System default's Claude login; managed accounts do not use it.",
  ]);
  expect(api.calls.some(c => c.name === "accountsEnvWarning")).toBe(true);
  expect(within(screen.getByRole("region", { name: "Codex" })).queryByText(/is set in Termplex's environment/)).toBeNull();
});
