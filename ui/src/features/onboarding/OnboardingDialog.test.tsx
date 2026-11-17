import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { OnboardingDialog } from "./OnboardingDialog";
import accountsCss from "../accounts/accounts.css?raw";
beforeEach(() => setLanguage("en"));

// S-OB-3
test("setup uses shared dialog and action primitives with one primary action", async () => {
  renderWithApi(<OnboardingDialog onClose={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Set up your AI accounts" });
  expect(dialog).toHaveAccessibleDescription(/Claude Code and Codex do the work/);
  expect(dialog).toHaveStyle({ width: "520px" });
  expect(within(dialog).getByRole("button", { name: "Finish" })).toHaveClass("btn", "btn-default");
  expect(within(dialog).getByRole("button", { name: "Skip for now" })).toHaveClass("btn", "btn-outline");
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
});

// S-OB-3
test("welcome uses virtual System default and shared Add account, never creating a default record", async () => {
  const api = new FakeApi();
  api.health = { ...api.health, codex: null };
  const { user } = renderWithApi(<OnboardingDialog onClose={vi.fn()} />, api);
  const tools = screen.getByRole("list", { name: "Tools" });
  expect(await within(tools).findByText(/npm install -g @openai\/codex/)).toBeInTheDocument();
  const claude = await screen.findByRole("region", { name: "Claude" });
  await within(claude).findByRole("button", { name: /System default: ada@example.com/ });
  expect(api.seed.accounts).toEqual([]);
  expect(api.calls.some(c => c.name === "accountAdd")).toBe(false);
  await user.click(within(claude).getByRole("button", { name: "Add account" }));
  await act(async () => api.finishLogin({ as: { state: "logged_in", method: "account", email: "new@example.com", plan: null } }));
  expect(await within(claude).findByText("new@example.com")).toBeInTheDocument();
  expect(api.seed.accounts[0]?.config_dir).toBeTruthy();
});

// S-OB-1
test.each(["Finish", "Skip for now"])("%s saves the first-run flag", async button => {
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
  await user.click(screen.getByRole("button", { name: "Finish" }));
  expect(onClose).toHaveBeenCalledOnce();
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
});

// S-OB-1
test("a setup flag save error keeps the welcome dialog open", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<OnboardingDialog onClose={onClose} />);
  api.failNext("settingsSet", "database is locked");
  await user.click(screen.getByRole("button", { name: "Finish" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  expect(onClose).not.toHaveBeenCalled();
});
