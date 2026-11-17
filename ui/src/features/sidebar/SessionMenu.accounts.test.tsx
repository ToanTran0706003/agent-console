import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionMenu } from "./SessionMenu";
beforeEach(() => setLanguage("en"));
// S-AC-12
test("session menu never offers a per-session account switch", async () => {
  renderWithApi(<SessionMenu session={mkSession({ agent: "claude", mode: "chat" })} x={10} y={10} onClose={vi.fn()} />);
  act(() => useAccounts.getState().set([1, 2].map(n => ({ id: `${n}`, provider: "claude", label: `${n}@example.com`, config_dir: `D:/${n}`, is_default: n === 1 }))));
  await screen.findByRole("menu");
  expect(screen.queryByRole("menuitem", { name: "Switch account…" })).toBeNull();
});
