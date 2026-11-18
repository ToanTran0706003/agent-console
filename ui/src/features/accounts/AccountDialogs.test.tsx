import { act, screen } from "@testing-library/react";
import type { StatusEntry } from "../../state/accounts";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { AccountDialogs } from "./AccountDialogs";
import { AccountStatus } from "./AccountStatus";
beforeEach(() => setLanguage("en"));

// S-AC-5
test.each<[StatusEntry | undefined, string, string]>([
  [undefined, "Checking…", "badge-secondary"],
  ["failed", "Could not check", "badge-destructive"],
  [{ state: "logged_out", method: null, email: null, plan: null }, "Not logged in", "badge-warning"],
  [{ state: "unknown", method: null, email: null, plan: null }, "Login status unknown", "badge-secondary"],
  [{ state: "logged_in", method: "account", email: "ada@example.com", plan: "max" }, "Logged in as ada@example.com · Max", "badge-success"],
  [{ state: "logged_in", method: "api_key", email: null, plan: null }, "Using an API key", "badge-success"],
])("account status exposes its full text and shared badge for %s", async (entry, text, variant) => {
  const { user } = renderWithApi(<AccountStatus provider="claude" configDir={null} />);
  act(() => useAccounts.setState({ status: entry ? { "claude|": entry } : {} }));
  const status = screen.getByRole("status", { name: text });
  expect(status).toHaveClass("acc-status", "badge", variant);
  expect(status.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
  expect(status).not.toHaveAttribute("title");
  await user.hover(status);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(text);
});

// S-OB-1
test("welcome opens only after reading an unfinished setup flag", async () => {
  const { api } = renderWithApi(<AccountDialogs />);
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: false }));
  expect(await screen.findByRole("dialog", { name: "Get started with Agent Console" })).toBeInTheDocument();
});

// S-OB-4
test("setup can be reopened independently of the saved flag", async () => {
  const { api } = renderWithApi(<AccountDialogs />);
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: true }));
  act(() => useAccounts.getState().openSetup());
  expect(await screen.findByRole("dialog", { name: "Get started with Agent Console" })).toBeInTheDocument();
});
