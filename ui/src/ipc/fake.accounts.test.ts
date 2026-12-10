import { expect, test } from "vitest";
import type { Session } from "../bindings/Session";
import type { SwitchAsk } from "../bindings/SwitchAsk";
import { FakeApi } from "./fake";
import { statusKey } from "./seed";
const identity = { state: "logged_in", method: "account", email: "ada@example.com", plan: null } as const;

// S-AC-1
test("FakeApi migrates legacy default records and session references", async () => {
  const api = new FakeApi();
  api.seed.accounts.push({ id: "legacy", provider: "claude", label: "Default", config_dir: null, is_default: true });
  api.sessions[0]!.account_id = "legacy";
  expect(await api.accountsList()).toEqual([]);
  expect(api.sessions[0]!.account_id).toBeNull();
});

// S-AC-3
test.each(["claude", "codex"] as const)("%s commits its login identity and the provider-specific selection", async provider => {
  const api = new FakeApi();
  const done = api.accountLogin(provider, null, "request", () => {});
  expect(await api.accountsList()).toEqual([]);
  api.finishLogin({ as: identity });
  const [account] = await done;
  expect(account).toMatchObject({ label: identity.email, is_default: provider === "codex" });
  expect(account?.last_authenticated_at).toBeTruthy();
});

// S-AC-7
test("failed and cancelled login never create a managed account", async () => {
  const api = new FakeApi();
  const failed = api.accountLogin("codex", null, "failed", () => {});
  api.finishLogin({ code: 1 });
  await expect(failed).rejects.toThrow("Codex sign-in failed");
  const cancelled = api.accountLogin("claude", null, "cancelled", () => {});
  await api.accountLoginCancel("cancelled");
  await expect(cancelled).rejects.toThrow("cancelled");
  expect(await api.accountsList()).toEqual([]);
});

// S-AC-9
test("Remove of the selection falls back to System default, never another account", async () => {
  const api = new FakeApi();
  await api.accountAddIsolated("codex", "first@example.com");
  const list = await api.accountAddIsolated("codex", "second@example.com");
  await api.accountRemove(list.find(a => a.is_default)!.id);
  expect((await api.accountsList()).every(a => !a.is_default)).toBe(true);
});

// S-AC-14: the fake offers no sign-in terminal on a folder the caller names, and no add of a folder it did not make.
test("fake_has_no_sign_in_pty_and_no_free_folder_add", () => {
  const api = new FakeApi() as unknown as Record<string, unknown>;
  for (const name of ["loginOpen", "loginWrite", "loginResize", "loginClose", "accountAdd"]) expect(api[name], name).toBeUndefined();
});

// S-AC-8: there is no per-session account, so the fake has no way to move one session to another account.
test("fake_has_no_session_account_switch", () => {
  const api = new FakeApi() as unknown as Record<string, unknown>;
  expect(api.sessionSetAccount).toBeUndefined();
});

// S-AC-16: like the core, a Claude switch asks about the running local Claude terminals on another account (team members
// and other sessions left out); a newer switch replaces the question, Restart moves the ticked ones in place, and "Don't
// ask again" saves Restart, after which a switch restarts them without asking.
test("fake_account_switch_ask_and_answer", async () => {
  const api = new FakeApi();
  const a = (await api.accountAddIsolated("claude", "a@example.com")).find(x => x.label === "a@example.com")!;
  const b = (await api.accountAddIsolated("claude", "b@example.com")).find(x => x.label === "b@example.com")!;
  for (const account of [a, b]) api.seed.auth[statusKey("claude", account.config_dir)] = identity;
  const terminal = (id: string, rest: Partial<Session> = {}): Session => ({ ...structuredClone(api.seed.sessions[0]!), id, title: id, mode: "terminal", agent: "claude", state: "waiting_input", account_id: a.id, team: null, ...rest });
  api.seed.sessions.push(
    terminal("t-one"), terminal("t-two"),
    terminal("t-lead", { team: { role: "lead" } }), terminal("t-asleep", { state: "sleeping" }),
    terminal("t-on-b", { account_id: b.id }), terminal("t-codex", { agent: "codex" }), terminal("t-chat", { mode: "chat" }),
  );
  const asks: SwitchAsk[] = [];
  api.on("account-switch-ask", ask => asks.push(ask));
  await api.accountSelect("claude", b.id);
  expect(asks).toHaveLength(1);
  expect(asks[0]).toMatchObject({ account_label: "b@example.com", sessions: [
    { session_id: "t-one", title: "t-one", resumes: true }, { session_id: "t-two", title: "t-two", resumes: true },
  ] });
  await api.accountSelect("claude", null);
  expect(asks).toHaveLength(2);
  expect(asks[1]!.account_label).toBeNull();
  await expect(api.accountSwitchAnswer(asks[0]!.id, ["t-one"], false)).rejects.toThrow("[not_found]");
  await api.accountSwitchAnswer(asks[1]!.id, ["t-one"], true);
  const byId = (id: string) => api.seed.sessions.find(x => x.id === id)!;
  expect(byId("t-one").account_id).toBeNull();
  expect(byId("t-two").account_id).toBe(a.id);
  expect(api.seed.settings.accounts.running_claude).toBe("restart");
  await expect(api.accountSwitchAnswer(asks[1]!.id, [], false)).rejects.toThrow("[not_found]");
  // Restart: the next switch moves them without asking
  await api.accountSelect("claude", b.id);
  expect(asks).toHaveLength(2);
  expect(["t-one", "t-two"].map(id => byId(id).account_id)).toEqual([b.id, b.id]);
});
