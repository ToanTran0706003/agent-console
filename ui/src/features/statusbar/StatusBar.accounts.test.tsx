import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import type { SwitchReview } from "../../bindings/SwitchReview";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { useAccounts } from "../../state/accounts";
import { useSessions } from "../../state/sessions";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { CodexRestartChip } from "../terminal/TerminalView";
import { StatusBar } from "./StatusBar";

beforeEach(() => setLanguage("en"));
function profiles() {
  const api = new FakeApi();
  api.seed.accounts.push({ id: "work", provider: "claude", label: "work@example.com", config_dir: "D:/work", is_default: false });
  api.seed.auth["claude|D:/work"] = { state: "logged_in", method: "account", email: "work@example.com", plan: null };
  return api;
}

// S-AC-11
test("chip keeps System default until the switch review is confirmed", async () => {
  const { api, user } = renderWithApi(<StatusBar />, profiles());
  const reviews: SwitchReview[] = [];
  api.on("account-switch-review", review => reviews.push(review));
  await user.click(await screen.findByRole("button", { name: /Open Claude details/ }));
  const menu = await screen.findByRole("menu");
  expect(await within(menu).findByRole("menuitemradio", { name: /System default/ })).toHaveAttribute("aria-checked", "true");
  await user.click(await within(menu).findByRole("menuitemradio", { name: "work@example.com" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "accountSelect", args: ["claude", "work"] }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(reviews).toHaveLength(1);
  expect(reviews[0]).toMatchObject({ provider: "claude", previous_id: null, target_id: "work" });
  expect(within(menu).getByRole("menuitemradio", { name: /System default/ })).toHaveAttribute("aria-checked", "true");
  expect(api.seed.accounts[0]!.is_default).toBe(false);
  await act(async () => {
    await api.accountSwitchConfirm(reviews[0]!.review.id, true);
    useAccounts.getState().set(await api.accountsList());
  });
  await waitFor(() => expect(within(menu).getByRole("menuitemradio", { name: /work@example.com/ })).toHaveAttribute("aria-checked", "true"));
  await user.click(within(menu).getByRole("menuitemradio", { name: "System default" }));
  await waitFor(() => expect(api.seed.accounts.every(a => !a.is_default)).toBe(true));
});

// S-GL-13
test.each([
  ["[internal] select failed", "Claude account update failed."],
  ["[account_provider_mismatch] the account belongs to another provider", "This account uses a different provider"],
])("shows and copies the account switch title for %s", async (diagnostic, title) => {
  const { api, user } = renderWithApi(<StatusBar />, profiles());
  await user.click(await screen.findByRole("button", { name: /Open Claude details/ }));
  const menu = await screen.findByRole("menu");
  api.failNext("accountSelect", diagnostic);
  await user.click(await within(menu).findByRole("menuitemradio", { name: "work@example.com" }));
  const alert = await within(menu).findByRole("alert");
  expect(alert.querySelector("strong")?.textContent).toBe(title);
  await user.click(within(alert).getByRole("button", { name: "Copy details" }));
  expect(await navigator.clipboard.readText()).toBe(`${title}\n\n${diagnostic}`);
});

// S-AC-11
test.each(["claude", "codex"] as const)("Manage Accounts deep-links to %s", async provider => {
  const { user } = renderWithApi(<StatusBar />, profiles());
  await user.click(await screen.findByRole("button", { name: new RegExp(provider, "i") }));
  await user.click(await screen.findByRole("menuitem", { name: provider === "claude" ? "Manage Accounts…" : "Add another account…" }));
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "accounts" });
  expect(useAccounts.getState().targetProvider).toBe(provider);
});

// S-AC-11
test("signed-out Claude appears in its own group with inline Sign in", async () => {
  const api = profiles();
  delete api.seed.auth["claude|D:/work"];
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /Open Claude details/ }));
  expect(await screen.findByText("Signed out")).toBeInTheDocument();
  expect(screen.queryByRole("menuitemradio", { name: "work@example.com" })).toBeNull();
  await user.click(screen.getByRole("menuitem", { name: "Sign in" }));
  expect(api.calls.find(c => c.name === "accountLogin")?.args.slice(0, 2)).toEqual(["claude", "work"]);
});

/** The chip of a terminal session's view, as the session list has the session now. */
function Chip({ id }: { id: string }) {
  const session = useSessions(s => s.byId[id]);
  return session ? <CodexRestartChip session={session} /> : null;
}

// S-AC-16: a running local Codex terminal whose last launch was not on the Codex choice keeps that account. Its terminal
// shows "On <old account>", which opens the reference app's words with Keep old account and Restart, and the status bar
// counts it, with Restart all. A Codex terminal on the choice, a sleeping one, a remote one, a team member's and a Claude
// terminal are not counted. Keep old account takes it out of the count; Restart all and Restart restart on the choice.
test("a_stale_codex_terminal_shows_the_chip_and_the_status_line", async () => {
  const api = new FakeApi();
  api.seed.accounts.push(
    { id: "ca", provider: "codex", label: "ca@example.com", config_dir: "D:/ca", is_default: false },
    { id: "cb", provider: "codex", label: "cb@example.com", config_dir: "D:/cb", is_default: true },
  );
  const codex = { agent: "codex", mode: "terminal", state: "waiting_input", host_id: "local", account_id: "ca" } as const;
  api.sessions.splice(0, api.sessions.length,
    mkSession({ ...codex, id: "on-a", title: "on a" }),
    mkSession({ ...codex, id: "on-system", title: "on system", account_id: null, state: "working" }),
    mkSession({ ...codex, id: "on-b", account_id: "cb" }),
    mkSession({ ...codex, id: "asleep", state: "sleeping" }),
    mkSession({ ...codex, id: "remote", host_id: "ssh:box" }),
    mkSession({ ...codex, id: "worker", team: { role: "worker", lead_id: "on-b" } }),
    mkSession({ ...codex, id: "claude", agent: "claude" }),
  );
  const { user } = renderWithApi(<><StatusBar /><Chip id="on-a" /><Chip id="on-b" /></>, api);
  await act(async () => {
    await useSessions.getState().load(api);
    await useAccounts.getState().load();
  });
  const bar = screen.getByRole("contentinfo");
  expect(await within(bar).findByText("2 Codex sessions are still on the previous account")).toBeInTheDocument();
  expect(within(bar).getByRole("button", { name: "Restart all" })).toBeInTheDocument();
  // one chip: "on-b" runs on the choice
  expect(screen.getAllByRole("button", { name: /^On / })).toHaveLength(1);
  await user.click(screen.getByRole("button", { name: "On ca@example.com" }));
  const card = screen.getByRole("dialog", { name: "Codex is still signed in as ca@example.com" });
  expect(within(card).getByText("Restart this session to use cb@example.com. It stays on the previous account until you do.")).toBeInTheDocument();
  await user.click(within(card).getByRole("button", { name: "Keep old account" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(await within(bar).findByText("1 Codex session is still on the previous account")).toBeInTheDocument();
  // the chip still says where it runs
  expect(screen.getByRole("button", { name: "On ca@example.com" })).toBeInTheDocument();
  const restarts = () => api.calls.filter(c => c.name === "sessionRestartOnChoice").map(c => c.args);
  expect(restarts()).toEqual([]);
  await user.click(within(bar).getByRole("button", { name: "Restart" }));
  await waitFor(() => expect(restarts()).toEqual([["on-system"]]));
  await waitFor(() => expect(within(bar).queryByText(/still on the previous account/)).toBeNull());
  await user.click(screen.getByRole("button", { name: "On ca@example.com" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Restart" }));
  await waitFor(() => expect(screen.queryByRole("button", { name: /^On / })).toBeNull());
  expect(restarts()).toEqual([["on-system"], ["on-a"]]);
});
