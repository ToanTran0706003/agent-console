import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useAccounts } from "../../state/accounts";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => setLanguage("en"));

const WORK_DIR = "D:\\claude-work";
/** The default fake plus a second Claude login, "Work", that nobody is logged in under. */
function withWork() {
  const api = new FakeApi();
  api.seed.accounts.push({ id: "acc-work", provider: "claude", label: "Work", config_dir: WORK_DIR, is_default: false });
  return api;
}
const rowOf = async (id: string) => screen.findByTestId(`account-${id}`);

// S-AC-10
it("every account shows who is logged in under it, read when the page opens, once per login", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="accounts" />);
  expect(await within(await rowOf("acc-claude")).findByText("Logged in as ada@example.com · Max")).toBeInTheDocument();
  expect(await within(await rowOf("acc-codex")).findByText("Logged in as ada@example.com · Pro")).toBeInTheDocument();
  expect(api.calls.filter(c => c.name === "authStatus").map(c => c.args)).toEqual([["claude", null], ["codex", null]]);
});

// S-AC-10
it("an account nobody is logged in under offers Log in; a logged-in one offers Log in again", async () => {
  renderWithApi(<SettingsPage initialSection="accounts" />, withWork());
  const work = await rowOf("acc-work");
  expect(await within(work).findByText("Not logged in")).toBeInTheDocument();
  expect(within(work).getByRole("button", { name: "Log in" })).toBeInTheDocument();
  const claude = await rowOf("acc-claude");
  await within(claude).findByText("Logged in as ada@example.com · Max");
  expect(within(claude).getByRole("button", { name: "Log in again" })).toBeInTheDocument();
  expect(within(claude).queryByRole("button", { name: "Log in" })).toBeNull();
});

// S-AC-10
it("an API key is said to be one, and a status that cannot be read is said so", async () => {
  const api = withWork();
  api.seed.auth["claude|"] = { state: "logged_in", method: "api_key", email: null, plan: null };
  api.failNext("authStatus", "spawn failed");
  renderWithApi(<SettingsPage initialSection="accounts" />, api);
  // the first reading is the first login, claude's default: it fails, the others go on
  expect(await within(await rowOf("acc-claude")).findByText("Could not check")).toBeInTheDocument();
  expect(await within(await rowOf("acc-codex")).findByText("Logged in as ada@example.com · Pro")).toBeInTheDocument();
  await userEvent.setup().click(screen.getByRole("button", { name: "Check again" }));
  expect(await within(await rowOf("acc-claude")).findByText("Using an API key")).toBeInTheDocument();
});

// S-AC-10
it("a tool that is not installed is said so in its accounts' rows, with no way to log in", async () => {
  const api = new FakeApi();
  api.health = { ...api.health, codex: null };
  renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const codex = await rowOf("acc-codex");
  expect(await within(codex).findByText("Codex is not installed")).toBeInTheDocument();
  expect(within(codex).queryByRole("button", { name: /Log in/ })).toBeNull();
  // the other tool is not affected
  expect(within(await rowOf("acc-claude")).getByRole("button", { name: "Log in again" })).toBeInTheDocument();
});

// S-AC-10
it("Check again reads the tools and every login once more", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />, withWork());
  await within(await rowOf("acc-work")).findByText("Not logged in");
  api.seed.auth["claude|" + WORK_DIR] = { state: "logged_in", method: "account", email: "bob@example.com", plan: null };
  await user.click(screen.getByRole("button", { name: "Check again" }));
  expect(await within(await rowOf("acc-work")).findByText("Logged in as bob@example.com")).toBeInTheDocument();
  expect(api.calls.filter(c => c.name === "healthCheck").length).toBeGreaterThanOrEqual(2);
});

// S-AC-7
it("Log in opens the sign-in for that account's own login folder", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />, withWork());
  const work = await rowOf("acc-work");
  await user.click(await within(work).findByRole("button", { name: "Log in" }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "login", provider: "claude", configDir: WORK_DIR, label: "Work" });
  await user.click(within(await rowOf("acc-codex")).getByRole("button", { name: "Log in again" }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "login", provider: "codex", configDir: null, label: "Codex" });
});

// S-AC-4
it("rename turns the label into a field: Enter saves it, and the row has the new name", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />, withWork());
  const work = await rowOf("acc-work");
  await user.click(within(work).getByRole("button", { name: "Rename" }));
  const field = within(work).getByRole("textbox", { name: "New label" });
  expect(field).toHaveValue("Work");
  await user.clear(field);
  await user.type(field, "Client A{Enter}");
  expect(api.calls).toContainEqual({ name: "accountRename", args: ["acc-work", "Client A"] });
  expect(await within(work).findByText("Client A")).toBeInTheDocument();
  expect(within(work).queryByRole("textbox")).toBeNull();
});

// S-AC-4
it("Esc leaves the name as it was, and a name the provider has is refused where it is typed", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />, withWork());
  const work = await rowOf("acc-work");
  await user.click(within(work).getByRole("button", { name: "Rename" }));
  await user.type(within(work).getByRole("textbox", { name: "New label" }), "x{Escape}");
  expect(within(work).queryByRole("textbox")).toBeNull();
  expect(within(work).getByText("Work")).toBeInTheDocument();
  expect(api.calls.some(c => c.name === "accountRename")).toBe(false);
  await user.click(within(work).getByRole("button", { name: "Rename" }));
  const field = within(work).getByRole("textbox", { name: "New label" });
  await user.clear(field);
  await user.type(field, "Claude");
  await user.click(within(work).getByRole("button", { name: "Save" }));
  expect(await within(work).findByRole("alert")).toHaveTextContent("account label already exists");
  expect(within(work).getByRole("textbox", { name: "New label" })).toBeInTheDocument();
});

// S-AC-3
it("Sign in with another account opens the dialog that makes a login of its own", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  await user.click(await screen.findByRole("button", { name: "Sign in with another account…" }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "add" });
});

// S-OB-4
it("Run setup again opens the welcome flow whatever the flag says", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  await user.click(await screen.findByRole("button", { name: "Run setup again" }));
  expect(useAccounts.getState().setupOpen).toBe(true);
});

// S-OB-4
it("the new rows are found by search", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.type(await screen.findByRole("searchbox"), "setup");
  expect(await screen.findByRole("button", { name: "Run setup again" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Sign in with another account…" })).toBeNull();
});

// S-AC-9
it("removing the account an open session was on leaves the session on no account, and the list follows", async () => {
  const api = withWork();
  api.sessions.find(s => s.agent === "claude")!.account_id = "acc-work";
  const { user } = renderWithApi(<SettingsPage initialSection="accounts" />, api);
  const work = await rowOf("acc-work");
  await user.click(within(work).getByRole("button", { name: "Remove" }));
  await user.click(within(work).getByRole("button", { name: "Click again to remove" }));
  await waitFor(() => expect(screen.queryByTestId("account-acc-work")).toBeNull());
  expect(api.sessions.some(s => s.account_id === "acc-work")).toBe(false);
});
