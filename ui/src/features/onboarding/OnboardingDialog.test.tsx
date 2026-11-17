import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { AccountDialogs } from "../accounts/AccountDialogs";
import { OnboardingDialog } from "./OnboardingDialog";

beforeEach(() => setLanguage("en"));

/** A new install: nobody has an account yet, the flag is off, and Codex is not installed. Claude is logged in on this machine. */
function newInstall() {
  const api = new FakeApi();
  api.seed.accounts = [];
  api.seed.settings.onboarding_done = false;
  api.health = { git: "git version 2.54.0.windows.1", claude: "2.1.326 (Claude Code)", codex: null, webview: "157.0" };
  return api;
}

const show = (api = newInstall(), onClose = vi.fn()) => {
  const r = renderWithApi(<OnboardingDialog onClose={onClose} />, api);
  return { ...r, onClose };
};

// S-OB-3
test("the tools are listed with their versions, and what is missing says how to install it", async () => {
  const { api } = show();
  const dialog = await screen.findByRole("dialog", { name: "Set up your AI accounts" });
  await waitFor(() => expect(api.calls.some(c => c.name === "healthCheck")).toBe(true));
  const tools = within(dialog).getByRole("list", { name: "Tools" });
  expect(await within(tools).findByText("git version 2.54.0.windows.1")).toBeInTheDocument();
  expect(within(tools).getByText("2.1.326 (Claude Code)")).toBeInTheDocument();
  const codex = within(tools).getByRole("listitem", { name: "Codex" });
  expect(codex).toHaveTextContent("Not installed");
  expect(codex).toHaveTextContent("Install it with: npm install -g @openai/codex");
  expect(within(tools).getByRole("listitem", { name: "Claude Code" })).not.toHaveTextContent("Install it with");
  expect(within(dialog).getByRole("button", { name: "Check again" })).toBeInTheDocument();
});

// S-OB-3
test("Git missing says where to get it", async () => {
  const api = newInstall();
  api.health = { ...api.health, git: null };
  show(api);
  const tools = await screen.findByRole("list", { name: "Tools" });
  await waitFor(() => expect(within(tools).getByRole("listitem", { name: "Git" })).toHaveTextContent("Not installed"));
  expect(within(tools).getByRole("listitem", { name: "Git" })).toHaveTextContent("git-scm.com/download/win");
});

// S-OB-3
test("Check again reads the tools once more, so an install made meanwhile shows", async () => {
  const { api, user } = show();
  const tools = await screen.findByRole("list", { name: "Tools" });
  await waitFor(() => expect(within(tools).getByRole("listitem", { name: "Codex" })).toHaveTextContent("Not installed"));
  api.health = { ...api.health, codex: "codex-cli 0.166.0" };
  await user.click(screen.getByRole("button", { name: "Check again" }));
  await waitFor(() => expect(within(tools).getByRole("listitem", { name: "Codex" })).toHaveTextContent("codex-cli 0.166.0"));
  expect(within(tools).getByRole("listitem", { name: "Codex" })).not.toHaveTextContent("Not installed");
});

// S-OB-3
test("a CLI that is already logged in on this machine can be used as it is, with no sign-in", async () => {
  const { api, user } = show();
  const accounts = await screen.findByRole("list", { name: "Accounts" });
  const claude = await within(accounts).findByRole("listitem", { name: "Claude Code" });
  expect(await within(claude).findByText("Logged in as ada@example.com · Max")).toBeInTheDocument();
  await user.click(within(claude).getByRole("button", { name: "Use this account" }));
  expect(api.calls).toContainEqual({ name: "accountAdd", args: ["claude", "Claude", null] });
  expect(api.seed.accounts).toMatchObject([{ provider: "claude", label: "Claude", config_dir: null, is_default: true }]);
  // it is in use now: nothing left to press, and the sign-in was never asked for
  await waitFor(() => expect(within(claude).getByText("In use")).toBeInTheDocument());
  expect(within(claude).queryByRole("button", { name: "Use this account" })).toBeNull();
  expect(api.calls.some(c => c.name === "loginOpen")).toBe(false);
});

// S-OB-3
test("a CLI that is not installed gets no sign-in to start", async () => {
  show();
  const accounts = await screen.findByRole("list", { name: "Accounts" });
  const codex = await within(accounts).findByRole("listitem", { name: "Codex" });
  await waitFor(() => expect(codex).toHaveTextContent("Codex is not installed"));
  expect(within(codex).queryByRole("button")).toBeNull();
});

// S-OB-3
test("a CLI that is not logged in offers Log in, which opens its sign-in for the default login", async () => {
  const api = newInstall();
  api.health = { ...api.health, codex: "codex-cli 0.166.0" };
  delete api.seed.auth["codex|"];
  const { user } = show(api);
  const accounts = await screen.findByRole("list", { name: "Accounts" });
  const codex = await within(accounts).findByRole("listitem", { name: "Codex" });
  expect(await within(codex).findByText("Not logged in")).toBeInTheDocument();
  await user.click(within(codex).getByRole("button", { name: "Log in" }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "login", provider: "codex", configDir: null, label: "Codex" });
});

// S-OB-3
test("a login that was made in the sign-in shows in the list at once, and can then be used", async () => {
  const api = newInstall();
  api.health = { ...api.health, codex: "codex-cli 0.166.0" };
  delete api.seed.auth["codex|"];
  const { user } = renderWithApi(<AccountDialogs />, api);
  act(() => useAccounts.getState().openSetup());
  const accounts = await screen.findByRole("list", { name: "Accounts" });
  const codex = await within(accounts).findByRole("listitem", { name: "Codex" });
  await user.click(await within(codex).findByRole("button", { name: "Log in" }));
  const login = await screen.findByRole("dialog", { name: "Log in to Codex" });
  await waitFor(() => expect(api.calls.some(c => c.name === "loginOpen")).toBe(true));
  act(() => api.finishLogin({ as: { state: "logged_in", method: "account", email: "eve@example.com", plan: "plus" } }));
  expect(await within(login).findByText("Logged in as eve@example.com · Plus")).toBeInTheDocument();
  await user.click(within(login).getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog", { name: "Log in to Codex" })).toBeNull();
  // the welcome flow is still there under it, with the new login in its list
  expect(within(codex).getByText("Logged in as eve@example.com · Plus")).toBeInTheDocument();
  expect(within(codex).getByRole("button", { name: "Use this account" })).toBeInTheDocument();
});

// S-OB-3
test("accounts that exist already are listed with their login, and can be signed in again", async () => {
  const api = newInstall();
  api.seed.accounts = [
    { id: "acc-claude", provider: "claude", label: "Claude", config_dir: null, is_default: true },
    { id: "acc-w", provider: "claude", label: "Work", config_dir: "C:\\fake\\accounts\\claude-2", is_default: false },
  ];
  show(api);
  const accounts = await screen.findByRole("list", { name: "Accounts" });
  const work = await within(accounts).findByRole("listitem", { name: "Work" });
  expect(await within(work).findByText("Not logged in")).toBeInTheDocument();
  expect(within(work).getByText("In use")).toBeInTheDocument();
  expect(within(work).getByRole("button", { name: "Log in" })).toBeInTheDocument();
  const claude = within(accounts).getByRole("listitem", { name: "Claude" });
  expect(await within(claude).findByText("Logged in as ada@example.com · Max")).toBeInTheDocument();
});

// S-OB-3
test("Add another account opens the dialog for a login of its own", async () => {
  const { user } = show();
  await user.click(await screen.findByRole("button", { name: "Add another account…" }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "add" });
});

// S-OB-1
test("Finish turns the first-run flag on and closes", async () => {
  const { api, user, onClose } = show();
  await user.click(await screen.findByRole("button", { name: "Finish" }));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([{ onboarding_done: true }]);
  expect(useSettings.getState().settings?.onboarding_done).toBe(true);
});

// S-OB-1
test("Skip for now and Esc do the same: the flow is not asked again", async () => {
  const first = show();
  await first.user.click(await screen.findByRole("button", { name: "Skip for now" }));
  await waitFor(() => expect(first.onClose).toHaveBeenCalledTimes(1));
  expect(first.api.seed.settings.onboarding_done).toBe(true);
  first.unmount();
  const second = show();
  await screen.findByRole("dialog");
  await second.user.keyboard("{Escape}");
  await waitFor(() => expect(second.onClose).toHaveBeenCalledTimes(1));
  expect(second.api.seed.settings.onboarding_done).toBe(true);
});

// S-OB-4
test("run again on an install that is set up closes without saving anything", async () => {
  const api = newInstall();
  api.seed.settings.onboarding_done = true;
  const { user, onClose } = show(api);
  act(() => useSettings.getState().set({ ...api.seed.settings }));
  await user.click(await screen.findByRole("button", { name: "Finish" }));
  expect(onClose).toHaveBeenCalledTimes(1);
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
});

// S-OB-1
test("a flag that cannot be saved is shown, and the dialog stays so nothing is lost", async () => {
  const api = newInstall();
  const { user, onClose } = show(api);
  api.failNext("settingsSet", "database is locked");
  await user.click(await screen.findByRole("button", { name: "Finish" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  expect(onClose).not.toHaveBeenCalled();
});

test("the welcome text is in the language of the interface", async () => {
  setLanguage("vi");
  show();
  expect(await screen.findByRole("dialog", { name: "Thiết lập tài khoản AI" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Hoàn tất" })).toBeInTheDocument();
});
