import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { renderWithApi } from "../test/render";
import { useAccounts } from "./accounts";
import { useSessions } from "./sessions";

/** The store works through `currentApi()`, which `renderWithApi` sets; the stores are reset by it as well. */
function fresh(api = new FakeApi()) {
  renderWithApi(<></>, api);
  return api;
}

test("load reads the accounts once, and not the tools: those are asked for by whoever shows them", async () => {
  const api = fresh();
  await useAccounts.getState().load();
  await useAccounts.getState().load();
  expect(useAccounts.getState().list.map(a => a.id)).toEqual(["acc-claude", "acc-codex"]);
  expect(api.calls.filter(c => c.name === "accountsList")).toHaveLength(1);
  expect(api.calls.some(c => c.name === "healthCheck")).toBe(false);
  expect(useAccounts.getState().health).toBeNull();
});

test("the tools are read on request; a check that fails leaves health empty, which reads as nothing known to be missing", async () => {
  const api = fresh();
  await useAccounts.getState().refreshHealth();
  expect(useAccounts.getState().health?.claude).toBe("Claude Code 2.1.0");
  api.failNext("healthCheck", "boom");
  await useAccounts.getState().refreshHealth();
  expect(useAccounts.getState().health).toBeNull();
});

test("check says checking while the CLI is asked, then what it answered; a CLI that cannot be asked is failed", async () => {
  const api = fresh();
  const pending = useAccounts.getState().check("claude", null);
  expect(useAccounts.getState().status["claude|"]).toBe("checking");
  await pending;
  expect(useAccounts.getState().status["claude|"]).toMatchObject({ state: "logged_in", email: "ada@example.com" });
  api.failNext("authStatus", "spawn failed");
  await useAccounts.getState().check("codex", null);
  expect(useAccounts.getState().status["codex|"]).toBe("failed");
});

test("checkAccounts asks once per login folder, not once per account", async () => {
  const api = fresh();
  await useAccounts.getState().load();
  useAccounts.getState().set((await api.accountAdd("claude", "second", null)).map(a => a)); // same folder (the default one)
  await useAccounts.getState().checkAccounts();
  expect(api.calls.filter(c => c.name === "authStatus").map(c => c.args)).toEqual([["claude", null], ["codex", null]]);
  await useAccounts.getState().checkAccounts("codex");
  expect(api.calls.filter(c => c.name === "authStatus").map(c => c.args).slice(2)).toEqual([["codex", null]]);
});

test("setDefault moves the default and reads the sessions again: the ones that followed it were pinned", async () => {
  const api = fresh();
  await useSessions.getState().load(api);
  await useAccounts.getState().load();
  const follower = Object.values(useSessions.getState().byId).find(s => s.agent === "claude" && s.account_id === null)!;
  useAccounts.getState().set(await api.accountAdd("claude", "b", null));
  const b = useAccounts.getState().list.find(a => a.label === "b")!;
  await useAccounts.getState().setDefault(b.id);
  expect(useAccounts.getState().list.find(a => a.id === b.id)!.is_default).toBe(true);
  expect(useSessions.getState().byId[follower.id]!.account_id).toBe("acc-claude");
});

test("remove drops the account and reads the sessions again", async () => {
  const api = fresh();
  await useSessions.getState().load(api);
  await useAccounts.getState().load();
  useAccounts.getState().set(await api.accountAdd("claude", "b", null));
  const b = useAccounts.getState().list.find(a => a.label === "b")!;
  api.sessions.find(s => s.agent === "claude")!.account_id = b.id;
  await useAccounts.getState().remove(b.id);
  expect(useAccounts.getState().list.some(a => a.id === b.id)).toBe(false);
  expect(Object.values(useSessions.getState().byId).some(s => s.account_id === b.id)).toBe(false);
});

test("dialogs: one of login, add or pick at a time, and the setup flow is a flag of its own so a login can open over it", () => {
  fresh();
  const s = useAccounts.getState();
  s.openSetup();
  s.openDialog({ kind: "login", provider: "codex", configDir: null, label: "Codex" });
  expect(useAccounts.getState().setupOpen).toBe(true);
  expect(useAccounts.getState().dialog).toEqual({ kind: "login", provider: "codex", configDir: null, label: "Codex" });
  useAccounts.getState().openDialog({ kind: "add" });
  expect(useAccounts.getState().dialog).toEqual({ kind: "add" });
  useAccounts.getState().closeDialog();
  expect(useAccounts.getState().dialog).toBeNull();
  expect(useAccounts.getState().setupOpen).toBe(true);
  useAccounts.getState().closeSetup();
  expect(useAccounts.getState().setupOpen).toBe(false);
});
