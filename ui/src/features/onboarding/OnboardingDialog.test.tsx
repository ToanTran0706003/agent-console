import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { OnboardingDialog } from "./OnboardingDialog";
import accountsCss from "../accounts/accounts.css?raw";
beforeEach(() => setLanguage("en"));

// S-OB-3
test("setup uses shared dialog and action primitives with one primary action", async () => {
  renderWithApi(<OnboardingDialog onClose={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Get started with Agent Console" });
  expect(dialog).toHaveAccessibleDescription("Agent Console runs Claude Code and Codex on your computer. A quick check before you start.");
  expect(dialog).toHaveStyle({ width: "520px" });
  expect(within(dialog).getByRole("button", { name: "Get started" })).toHaveClass("btn", "btn-default");
  expect(within(dialog).getByRole("button", { name: "Skip for now" })).toHaveClass("btn", "btn-ghost");
  expect(within(dialog).getByRole("button", { name: "Check again" })).toHaveClass("btn", "btn-outline", "btn-sm");
  expect(within(dialog).getByRole("button", { name: "Close" })).toHaveClass("btn", "btn-ghost");
  expect(dialog.querySelectorAll(".btn-default")).toHaveLength(1);
  const tools = within(dialog).getByRole("list", { name: "Tools" });
  expect((await within(tools).findByText("git version 2.54.0")).closest(".acc-status")).toHaveClass("badge", "badge-success");
});

// S-OB-3
test("account styles use the design scale and reserve stable status width", () => {
  expect(accountsCss.split("\n")[0]).toBe("/* @scale-checked */");
  expect(accountsCss).not.toMatch(/var\(--(?:canvas|surface|shell|bg2|bg3|line|line-strong|text|sub|faint|blue|blue-soft|acc|acc-hover|on-acc|bub|badge|ok|ok-soft|warn|warn-soft|bad|bad-soft|org|org-soft|branch|r|mono|term|termtext|shadow)\)/);
  expect(accountsCss).not.toMatch(/\.acc-btn|\.acc-form\s+(?:input|select)|\.account-badge/);
  expect(accountsCss).toMatch(/\.acc-status\s*\{[^}]*width:\s*240px/);
  expect(accountsCss).toMatch(/\.acc-status-text\s*\{[^}]*text-overflow:\s*ellipsis/);
  expect(accountsCss).toMatch(/\.ob-row\s*\{[^}]*font-size:\s*14px;[^}]*line-height:\s*20px/);
  expect(accountsCss).not.toMatch(/text-transform:\s*uppercase/);
  expect(accountsCss).toMatch(/\.ob-compact \.ob-row\s*\{[^}]*grid-template-columns:\s*88px minmax\(0, 1fr\) 108px/);
});

// S-OB-3
test("welcome shows one login row per provider and reuses sign in without creating a default record", async () => {
  const api = new FakeApi();
  api.health = { ...api.health, codex: null };
  api.seed.auth["claude|"] = { state: "logged_out", method: null, email: null, plan: null };
  const { user } = renderWithApi(<OnboardingDialog onClose={vi.fn()} />, api);
  const tools = screen.getByRole("list", { name: "Tools" });
  expect(await within(tools).findByText("Not installed")).toHaveClass("acc-status-text");
  const claude = await screen.findByRole("region", { name: "Claude" });
  await within(claude).findByText("Not signed in");
  expect(api.seed.accounts).toEqual([]);
  expect(api.calls.some(c => c.name === "accountAdd")).toBe(false);
  expect(screen.queryByRole("button", { name: "Add account" })).toBeNull();
  await user.click(within(claude).getByRole("button", { name: "Sign in" }));
  await act(async () => api.finishLogin({ as: { state: "logged_in", method: "account", email: "new@example.com", plan: null } }));
  expect(await within(claude).findByText("new@example.com")).toBeInTheDocument();
  expect(api.seed.accounts[0]?.config_dir).toBeTruthy();
  expect(within(claude).queryByRole("button", { name: "Sign in" })).toBeNull();
  expect(screen.getAllByRole("region")).toHaveLength(2);
});

// S-OB-3
test("missing providers use only existing install-docs actions; Git has no unsupported link", async () => {
  const api = new FakeApi();
  api.health = { ...api.health, git: null, claude: null, codex: null };
  const { user } = renderWithApi(<OnboardingDialog onClose={vi.fn()} />, api);
  const tools = screen.getByRole("list", { name: "Tools" });
  await waitFor(() => expect(within(tools).getAllByText("Not installed")).toHaveLength(3));
  const git = within(tools).getByRole("listitem", { name: "Git" });
  expect(within(git).queryByRole("button")).toBeNull();
  for (const label of ["Claude Code", "Codex"]) {
    const row = within(tools).getByRole("listitem", { name: label });
    expect(within(row).getByText("Not installed").closest(".acc-status")).toHaveClass("badge-outline");
    await user.click(within(row).getByRole("button", { name: "How to install" }));
  }
  expect(api.calls.filter(c => c.name === "openDocsUrl").map(c => c.args[0])).toEqual([
    "https://docs.anthropic.com/en/docs/claude-code/setup", "https://github.com/openai/codex",
  ]);
});

// S-OB-1
test.each(["Get started", "Skip for now"])("%s saves the first-run flag", async button => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<OnboardingDialog onClose={onClose} />);
  await user.click(screen.getByRole("button", { name: button }));
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  expect(api.seed.settings.onboarding_done).toBe(true);
});

// S-OB-4
test("re-running completed setup closes without another settings write", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<OnboardingDialog onClose={onClose} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: true }));
  await user.click(screen.getByRole("button", { name: "Get started" }));
  expect(onClose).toHaveBeenCalledOnce();
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
});

// S-OB-1
test("a setup flag save error keeps the welcome dialog open", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<OnboardingDialog onClose={onClose} />);
  api.failNext("settingsSet", "database is locked");
  await user.click(screen.getByRole("button", { name: "Get started" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  expect(onClose).not.toHaveBeenCalled();
});

// S-OB-3, S-OB-4
test("account management finishes setup and opens Settings Accounts; tool recheck still works", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<OnboardingDialog onClose={onClose} />);
  const tools = screen.getByRole("list", { name: "Tools" });
  await within(tools).findByText("git version 2.54.0");
  api.health.git = "git version 2.55.0";
  await user.click(screen.getByRole("button", { name: "Check again" }));
  expect(await within(tools).findByText("git version 2.55.0")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Manage accounts in Settings" }));
  expect(onClose).toHaveBeenCalledOnce();
  expect(api.seed.settings.onboarding_done).toBe(true);
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "accounts" });
});
