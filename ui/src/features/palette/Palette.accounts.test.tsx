import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { Account } from "../../bindings/Account";
import { setLanguage } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";

beforeEach(() => setLanguage("en"));

const WORK: Account = { id: "acc-work", provider: "claude", label: "Work", config_dir: "D:\\claude-work", is_default: false };
const ONE_EACH: Account[] = [
  { id: "acc-claude", provider: "claude", label: "Claude", config_dir: null, is_default: true },
  { id: "acc-codex", provider: "codex", label: "Codex", config_dir: null, is_default: true },
];

/** The palette open with the store holding `accounts` (the window's host reads them in the real app). */
function open(accounts: Account[]) {
  const r = renderWithApi(<Palette />);
  act(() => useAccounts.getState().set(accounts));
  act(() => useUi.getState().setPaletteOpen(true));
  return r;
}

// S-AC-11
test("a provider with two accounts has a switch action in the palette, which opens the picker for that provider", async () => {
  const { user } = open([...ONE_EACH, WORK]);
  await user.type(await screen.findByRole("combobox"), "switch");
  expect(await screen.findByRole("option", { name: /Switch Claude account…/ })).toBeInTheDocument();
  // Codex has one account: nothing to switch to
  expect(screen.queryByRole("option", { name: /Switch Codex account…/ })).toBeNull();
  await user.click(screen.getByRole("option", { name: /Switch Claude account…/ }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "pick", provider: "claude" });
  expect(useUi.getState().paletteOpen).toBe(false);
});

// S-AC-11
test("both providers with two accounts: both actions, Claude then Codex", async () => {
  const codexTwo: Account = { id: "acc-codex2", provider: "codex", label: "Home", config_dir: "D:\\codex-home", is_default: false };
  const { user } = open([...ONE_EACH, WORK, codexTwo]);
  await user.type(await screen.findByRole("combobox"), "switch");
  const names = screen.getAllByRole("option").map(o => o.textContent ?? "");
  expect(names.filter(n => /Switch (Claude|Codex) account/.test(n)).map(n => /Claude|Codex/.exec(n)![0])).toEqual(["Claude", "Codex"]);
});

// S-AC-11
test("with one account each there is nothing to switch, and the palette does not offer it", async () => {
  const { user } = open(ONE_EACH);
  await user.type(await screen.findByRole("combobox"), "switch account");
  expect(screen.queryByRole("option", { name: /Switch (Claude|Codex) account/ })).toBeNull();
});

// S-OB-4
test("Set up AI accounts is an action that opens the welcome flow", async () => {
  const { user } = open(ONE_EACH);
  await user.type(await screen.findByRole("combobox"), "set up ai");
  await user.click(await screen.findByRole("option", { name: /Set up AI accounts…/ }));
  expect(useAccounts.getState().setupOpen).toBe(true);
});
