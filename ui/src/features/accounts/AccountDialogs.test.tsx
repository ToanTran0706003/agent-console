import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { AccountDialogs } from "./AccountDialogs";
beforeEach(() => setLanguage("en"));

// S-OB-1
test("welcome opens only after reading an unfinished setup flag", async () => {
  const { api } = renderWithApi(<AccountDialogs />);
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: false }));
  expect(await screen.findByRole("dialog", { name: "Set up your AI accounts" })).toBeInTheDocument();
});

// S-OB-4
test("setup can be reopened independently of the saved flag", async () => {
  const { api } = renderWithApi(<AccountDialogs />);
  act(() => useSettings.getState().set({ ...api.seed.settings, onboarding_done: true }));
  act(() => useAccounts.getState().openSetup());
  expect(await screen.findByRole("dialog", { name: "Set up your AI accounts" })).toBeInTheDocument();
});
