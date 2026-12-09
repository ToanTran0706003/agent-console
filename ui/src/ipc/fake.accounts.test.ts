import { expect, test } from "vitest";
import { FakeApi } from "./fake";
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
