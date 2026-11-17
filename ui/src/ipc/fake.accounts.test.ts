import { expect, test } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

test("fake accounts add, default, remove", async () => {
  const api = new FakeApi(defaultSeed());
  const a = await api.accountAdd("claude", "profile 1", null);
  expect(a.find(x => x.label === "profile 1")).toBeTruthy();
  const id = a.find(x => x.label === "profile 1")!.id;
  expect((await api.accountSetDefault(id)).filter(x => x.provider === "claude" && x.is_default)).toHaveLength(1);
  expect((await api.accountRemove(id)).some(x => x.id === id)).toBe(false);
});

test("the seed has one default account per provider, with no config folder", async () => {
  const list = await new FakeApi().accountsList();
  expect(list).toMatchObject([
    { provider: "claude", label: "Claude", config_dir: null, is_default: true },
    { provider: "codex", label: "Codex", config_dir: null, is_default: true },
  ]);
});

test("every account call is a logged command with its arguments", async () => {
  const api = new FakeApi();
  await api.accountsList();
  const list = await api.accountAdd("codex", "work", "D:\\cfg");
  const work = list.find(a => a.label === "work")!;
  await api.accountSetDefault(work.id);
  await api.accountRemove(work.id);
  expect(api.calls.map(c => c.name)).toEqual(["accountsList", "accountAdd", "accountSetDefault", "accountRemove"]);
  expect(api.calls[1]!.args).toEqual(["codex", "work", "D:\\cfg"]);
  api.failNext("accountAdd", "database is locked");
  await expect(api.accountAdd("codex", "other", null)).rejects.toThrow("database is locked");
});

test("add keeps the config folder, trims the label and makes the first account of a provider its default", async () => {
  const api = new FakeApi();
  api.seed.accounts = [];
  const [first] = await api.accountAdd("claude", "  p1  ", "D:\\claude-p1");
  expect(first).toMatchObject({ provider: "claude", label: "p1", config_dir: "D:\\claude-p1", is_default: true });
  const both = await api.accountAdd("claude", "p2", null);
  expect(both.map(a => a.is_default)).toEqual([true, false]);
  // the first Codex account is a default too: the rule is per provider
  const withCodex = await api.accountAdd("codex", "c1", null);
  expect(withCodex.find(a => a.provider === "codex")!.is_default).toBe(true);
});

test("add refuses an empty label and a label the provider already has; another provider may reuse it", async () => {
  const api = new FakeApi();
  await expect(api.accountAdd("claude", "   ", null)).rejects.toThrow("account label is empty");
  await expect(api.accountAdd("claude", "Claude", null)).rejects.toThrow("account label already exists");
  await expect(api.accountAdd("codex", "Claude", null)).resolves.toBeTruthy();
  expect(await api.accountsList()).toHaveLength(3);
});

test("setDefault leaves exactly one default per provider and does not touch the other provider", async () => {
  const api = new FakeApi();
  const list = await api.accountAdd("claude", "b", null);
  const b = list.find(a => a.label === "b")!;
  const after = await api.accountSetDefault(b.id);
  expect(after.filter(a => a.provider === "claude" && a.is_default).map(a => a.label)).toEqual(["b"]);
  expect(after.find(a => a.provider === "codex")!.is_default).toBe(true);
  await expect(api.accountSetDefault("nope")).rejects.toThrow("not found: account nope");
});

test("removing the default hands the default to the provider's remaining account; sessions that used it lose it", async () => {
  const api = new FakeApi();
  const added = await api.accountAdd("claude", "b", null);
  const claude = added.find(a => a.label === "Claude")!;
  const b = added.find(a => a.label === "b")!;
  api.sessions.find(s => s.id === "s-run")!.account_id = claude.id;
  const after = await api.accountRemove(claude.id);
  expect(after.find(a => a.id === b.id)!.is_default).toBe(true);
  expect(api.sessions.find(s => s.id === "s-run")!.account_id).toBeNull();
  // the last account of a provider can go: that provider simply has no default
  const last = await api.accountRemove(b.id);
  expect(last.filter(a => a.provider === "claude")).toHaveLength(0);
  await expect(api.accountRemove("nope")).rejects.toThrow("not found: account nope");
});

test("the lists come back as copies", async () => {
  const api = new FakeApi();
  const list = await api.accountsList();
  list[0]!.label = "changed";
  expect((await api.accountsList())[0]!.label).toBe("Claude");
});
