import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";
beforeEach(() => setLanguage("en"));

// S-AC-12
test("palette has no account switch action even with multiple managed accounts", async () => {
  const { user } = renderWithApi(<Palette />);
  act(() => useAccounts.getState().set([1, 2].map(n => ({ id: `${n}`, provider: "claude", label: `${n}@example.com`, config_dir: `D:/${n}`, is_default: n === 1 }))));
  act(() => useUi.getState().setPaletteOpen(true));
  await user.type(await screen.findByRole("combobox"), "switch account");
  expect(screen.queryByRole("option", { name: /Switch .*account/ })).toBeNull();
});
// S-OB-4
test("Set up AI accounts still opens the welcome flow", async () => {
  const { user } = renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  await user.type(await screen.findByRole("combobox"), "set up ai");
  await user.click(await screen.findByRole("option", { name: /Set up AI accounts/ }));
  expect(useAccounts.getState().setupOpen).toBe(true);
});
