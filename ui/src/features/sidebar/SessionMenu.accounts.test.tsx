import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Account } from "../../bindings/Account";
import type { Session } from "../../bindings/Session";
import { setLanguage } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionMenu } from "./SessionMenu";

beforeEach(() => setLanguage("en"));

const TWO_CLAUDES: Account[] = [
  { id: "acc-claude", provider: "claude", label: "Claude", config_dir: null, is_default: true },
  { id: "acc-work", provider: "claude", label: "Work", config_dir: "D:\\claude-work", is_default: false },
  { id: "acc-codex", provider: "codex", label: "Codex", config_dir: null, is_default: true },
];

const open = (session: Session, accounts: Account[] = TWO_CLAUDES) => {
  const onClose = vi.fn();
  const r = renderWithApi(<SessionMenu session={session} x={10} y={10} onClose={onClose} />);
  act(() => useAccounts.getState().set(accounts));
  return { ...r, onClose };
};

// S-AC-12
test("a chat session of a provider with two accounts can have its account switched, which opens the picker for that session", async () => {
  const session = mkSession({ id: "s1", agent: "claude", mode: "chat" });
  const { user } = open(session);
  await user.click(await screen.findByRole("menuitem", { name: "Switch account…" }));
  expect(useAccounts.getState().dialog).toEqual({ kind: "pick", provider: "claude", sessionId: "s1" });
});

// S-AC-12
test("the menu offers nothing to switch to when the provider has one account, or the session is a terminal or a blank one", async () => {
  const one = open(mkSession({ id: "s1", agent: "codex", mode: "chat" }));
  await screen.findByRole("menu");
  expect(screen.queryByRole("menuitem", { name: "Switch account…" })).toBeNull();
  one.unmount();
  const terminal = open(mkSession({ id: "s2", agent: "claude", mode: "terminal" }));
  await screen.findByRole("menu");
  expect(screen.queryByRole("menuitem", { name: "Switch account…" })).toBeNull();
  terminal.unmount();
  open(mkSession({ id: "s3", agent: "blank", mode: "terminal" }));
  await screen.findByRole("menu");
  expect(screen.queryByRole("menuitem", { name: "Switch account…" })).toBeNull();
});
