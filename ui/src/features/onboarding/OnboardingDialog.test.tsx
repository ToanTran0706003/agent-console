import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { OnboardingDialog } from "./OnboardingDialog";
beforeEach(() => setLanguage("en"));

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
