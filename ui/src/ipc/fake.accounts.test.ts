import { expect, test } from "vitest";
import type { Session } from "../bindings/Session";
import type { SwitchReview } from "../bindings/SwitchReview";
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

test("approval stops only local sessions, then resumes only checked rows once", async () => {
  const api = new FakeApi();
  const a = (await api.accountAddIsolated("claude", "a")).find(x => x.label === "a")!;
  api.seed.auth[statusKey("claude", a.config_dir)] = identity;
  const row = (id: string, patch: Partial<Session> = {}): Session => ({ ...structuredClone(api.seed.sessions[0]!), id, title: id, host_id: "local", mode: "terminal", agent: "claude", state: "waiting_input", account_id: null, team: null, ...patch });
  const one = row("one"), two = row("two", { mode: "chat", state: "working" });
  const remote = row("remote", { host_id: "other" }), codex = row("other", { agent: "codex" });
  api.seed.sessions = [one, two, remote, codex];
  api.resumableAccounts.add(one.id);
  const requests: SwitchReview[] = [];
  api.on("account-switch-review", r => requests.push(r));
  await api.accountSelect("claude", a.id);
  expect(requests[0]!.review.sessions.map(s => s.session_id)).toEqual(["one", "two"]);
  await api.accountSelect("claude", a.id);
  await expect(api.accountSwitchConfirm(requests[0]!.review.id, true)).rejects.toThrow("[not_found]");
  expect(await api.accountSwitchConfirm(requests[1]!.review.id, false)).toBeNull();
  expect(two.state).toBe("working");
  await api.accountSelect("claude", a.id);
  api.accountStopFailures.add(two.id);
  await expect(api.accountSwitchConfirm(requests[2]!.review.id, true)).rejects.toThrow("[conflict]");
  expect((await api.accountsList()).some(x => x.is_default)).toBe(false);
  expect(one.state).toBe("sleeping");
  one.state = "waiting_input";
  api.accountStopFailures.clear();
  await api.accountSelect("claude", a.id);
  const offer = (await api.accountSwitchConfirm(requests[3]!.review.id, true))!;
  expect(offer.sessions.map(s => s.resumes)).toEqual([true,false]);
  expect([one.state,two.state,remote.state,codex.state]).toEqual(["sleeping","sleeping","waiting_input","waiting_input"]);
  await api.accountSwitchAnswer(offer.id, ["one","other"], false);
  expect(one.account_id).toBe(a.id);
  expect(two.state).toBe("sleeping");
  expect(codex.account_id).toBeNull();
  await expect(api.accountSwitchAnswer(offer.id, ["two"], false)).rejects.toThrow("[not_found]");
});

test("automatic Codex selection waits for review after sign-in", async () => {
  const api = new FakeApi();
  const s: Session = { ...structuredClone(api.seed.sessions[0]!), id:"existing", agent:"codex", mode:"terminal", host_id:"local", state:"working", account_id:null, team:null };
  api.seed.sessions = [s];
  const requests: SwitchReview[] = [];
  api.on("account-switch-review", r => requests.push(r));
  const done = api.accountLogin("codex", null, "request", () => {});
  api.finishLogin({ as: identity });
  const [added] = await done;
  expect(added?.is_default).toBe(false);
  expect(s.state).toBe("working");
  await api.accountSwitchConfirm(requests[0]!.review.id, true);
  expect(s.state).toBe("sleeping");
  expect((await api.accountsList())[0]?.is_default).toBe(true);
});

test("account selection waits for a review before stopping a local session", async () => {
  const api = new FakeApi();
  const a = (await api.accountAddIsolated("claude", "review-a")).find(x => x.label === "review-a")!;
  api.seed.auth[statusKey("claude", a.config_dir)] = identity;
  const local: Session = { ...structuredClone(api.seed.sessions[0]!), id: "active-review", host_id: "local", mode: "chat", agent: "claude", state: "working", account_id: null, team: null };
  api.seed.sessions = [local];
  const listed = await api.accountSelect("claude", a.id);
  expect(listed.find(x => x.id === a.id)?.is_default).toBe(false);
  expect(local.state).toBe("working");
});

test("an unsigned isolated Codex add cannot bypass review of a running session", async () => {
  const api = new FakeApi();
  api.seed.sessions = [{ ...structuredClone(api.seed.sessions[0]!), agent: "codex", host_id: "local", team: null, state: "working", account_id: null }];
  await expect(api.accountAddIsolated("codex", "pending")).rejects.toThrow("[conflict]");
  expect(await api.accountsList()).toEqual([]);
});
