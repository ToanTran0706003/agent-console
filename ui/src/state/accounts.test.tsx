import { expect, test } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { renderWithApi } from "../test/render";
import { useFlash } from "../ui/flash";
import { accountDetail, accountDisplayLabel, useAccounts } from "./accounts";

// S-GL-13
test.each([
  ["select", "accountSelect", "internal", "select failed", "Claude account update failed."],
  ["select", "accountSelect", "account_provider_mismatch", "the account belongs to another provider", "This account uses a different provider"],
  ["login", "accountLogin", "internal", "login failed", "Claude account update failed."],
] as const)("flashes the account %s title and keeps %s diagnostics (%s)", async (action, method, code, detail, title) => {
  setLanguage("en");
  const api = new FakeApi();
  renderWithApi(<></>, api);
  const diagnostic = `[${code}] ${detail}`;
  api.failNext(method, diagnostic);
  const store = useAccounts.getState();
  await expect(action === "select" ? store.select("claude", null) : store.login("claude")).rejects.toThrow(diagnostic);
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: title, code, detail });
});

// S-AC-1 S-AC-5
test("loads only managed accounts once and checks both virtual default logins", async () => {
  const api = new FakeApi();
  renderWithApi(<></>, api);
  await useAccounts.getState().load();
  await useAccounts.getState().load();
  expect(useAccounts.getState().list).toEqual([]);
  expect(api.calls.filter(c => c.name === "accountsList")).toHaveLength(1);
  await useAccounts.getState().checkAccounts();
  expect(api.calls.filter(c => c.name === "authStatus").map(c => c.args)).toEqual([["claude", null], ["codex", null]]);
});

// S-AC-7
test("provider login locks survive the settings pane and cancellation is silent", async () => {
  const api = new FakeApi();
  renderWithApi(<></>, api);
  const done = useAccounts.getState().login("claude");
  await useAccounts.getState().login("claude");
  expect(api.calls.filter(c => c.name === "accountLogin")).toHaveLength(1);
  await useAccounts.getState().cancel("claude");
  await done;
  expect(useAccounts.getState().pending).toEqual({});
  expect(useAccounts.getState().list).toEqual([]);
});

test("unreadable auth is failed and tools can be refreshed", async () => {
  const api = new FakeApi();
  renderWithApi(<></>, api);
  api.failNext("authStatus", "missing");
  await useAccounts.getState().check("claude", null);
  expect(useAccounts.getState().status["claude|"]).toBe("failed");
  await useAccounts.getState().refreshHealth();
  expect(useAccounts.getState().health?.claude).toBeTruthy();
});

// PERF.md: app_info answers from the last CLI probe; a re-check must probe (health_check) before it reads app_info
test("re-checking the tools asks app_info only after health_check", async () => {
  const api = new FakeApi();
  renderWithApi(<></>, api);
  let checked = false;
  api.healthCheck = async function (this: FakeApi) {
    await new Promise(resolve => setTimeout(resolve, 20));
    checked = true;
    return FakeApi.prototype.healthCheck.call(this);
  };
  const appInfo = api.appInfo.bind(api);
  let probedFirst: boolean | undefined;
  api.appInfo = async () => { probedFirst = checked; return appInfo(); };
  await useAccounts.getState().refreshHealth();
  expect(probedFirst).toBe(true);
});

// S-AC-4
test("Codex accounts sharing an email use workspace or a shortest unique id prefix", () => {
  const a = { id: "12345678aaaa", provider: "codex", label: "Ada@example.com", config_dir: "D:/a", is_default: false, organization: "Work" } as const;
  const b = { ...a, id: "12345678bbbb", label: "ada@example.com", organization: "Personal" };
  expect(accountDisplayLabel(a, [a, b])).toBe("Ada@example.com (Work)");
  expect(accountDetail(a, [a, { ...b, organization: "Work" }])).toBe("Work · 12345678a");
  expect(accountDetail(a, [a])).toBe("Work");
});
