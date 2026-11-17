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

test("rename trims the label and keeps it unique within the provider; its own name is not a clash", async () => {
  const api = new FakeApi();
  const list = await api.accountAdd("claude", "b", null);
  const b = list.find(a => a.label === "b")!;
  expect((await api.accountRename(b.id, "  work ")).find(a => a.id === b.id)!.label).toBe("work");
  await api.accountRename(b.id, "work");
  await expect(api.accountRename(b.id, "Claude")).rejects.toThrow("account label already exists");
  await expect(api.accountRename(b.id, "  ")).rejects.toThrow("account label is empty");
  await expect(api.accountRename("nope", "x")).rejects.toThrow("not found: account nope");
  // the other provider may use the name
  await expect(api.accountRename(b.id, "Codex")).resolves.toBeTruthy();
});

test("a separate login gets a folder of its own, and a second one another", async () => {
  const api = new FakeApi();
  const one = (await api.accountAddIsolated("codex", "work")).find(a => a.label === "work")!;
  const two = (await api.accountAddIsolated("codex", "home")).find(a => a.label === "home")!;
  expect(one.config_dir).toMatch(/^C:\\fake\\accounts\\codex-/);
  expect(one.config_dir).not.toBe(two.config_dir);
  expect(one.is_default).toBe(false);
  await expect(api.accountAddIsolated("codex", "work")).rejects.toThrow("account label already exists");
  expect(api.calls.filter(c => c.name === "accountAdd")).toHaveLength(0);
});

test("setDefault keeps the sessions that followed the default on the account they had", async () => {
  const api = new FakeApi();
  const b = (await api.accountAdd("claude", "b", null)).find(a => a.label === "b")!;
  const follows = api.sessions.find(s => s.agent === "claude" && s.account_id === null)!;
  const codex = api.sessions.find(s => s.agent === "codex" && s.account_id === null);
  await api.accountSetDefault(b.id);
  expect(follows.account_id).toBe("acc-claude");
  if (codex) expect(codex.account_id).toBeNull();
});

test("the seed has both default logins signed in, and a folder it does not know has nobody", async () => {
  const api = new FakeApi();
  expect(await api.authStatus("claude", null)).toEqual({ state: "logged_in", method: "account", email: "ada@example.com", plan: "max" });
  expect((await api.authStatus("codex", "D:\\elsewhere")).state).toBe("logged_out");
});

test("a sign-in prints, takes typing, and ends: a good end leaves the folder logged in", async () => {
  const api = new FakeApi();
  const ended: unknown[] = [];
  api.on("login-ended", e => ended.push(e));
  let out = "";
  const id = await api.loginOpen("claude", "D:\\cfg", 80, 24, data => (out += data));
  expect(out).toContain("fake sign-in for claude");
  await api.loginWrite(id, "abc\r");
  expect(out).toContain("abc\r\n> ");
  api.finishLogin({ as: { state: "logged_in", method: "account", email: "bob@example.com", plan: null } });
  expect(ended).toEqual([{ login_id: id, code: 0 }]);
  expect((await api.authStatus("claude", "D:\\cfg")).email).toBe("bob@example.com");
  await expect(api.loginWrite(id, "x")).rejects.toThrow("PTY exited");
  await api.loginClose(id); // over already: no error, no second event
  expect(ended).toHaveLength(1);
});

test("closing a sign-in that runs ends it, with no code", async () => {
  const api = new FakeApi();
  const ended: unknown[] = [];
  api.on("login-ended", e => ended.push(e));
  const id = await api.loginOpen("codex", null, 80, 24, () => {});
  await api.loginClose(id);
  expect(ended).toEqual([{ login_id: id, code: null }]);
  expect(() => api.finishLogin()).toThrow("no sign-in is open");
});

test("a session moves to another account of its provider: it sleeps, says so, and the same account is no change", async () => {
  const api = new FakeApi();
  const b = (await api.accountAdd("claude", "b", null)).find(a => a.label === "b")!;
  const events: string[] = [];
  api.on("session-changed", s => events.push(`${s.id}:${s.state}`));
  api.on("transcript-appended", e => events.push(`notice:${e.item.event.type}`));
  const running = api.sessions.find(s => s.agent === "claude" && s.mode === "chat" && s.state === "waiting_input")!;
  const moved = await api.sessionSetAccount(running.id, b.id);
  expect(moved).toMatchObject({ account_id: b.id, state: "sleeping" });
  expect(events).toEqual(["notice:notice", `${running.id}:sleeping`]);
  expect(api.seed.transcripts[running.id]!.at(-1)!.event).toEqual({ type: "notice", text: "notice.account_switched" });
  await api.sessionSetAccount(running.id, b.id);
  expect(events).toHaveLength(2);
  // the default it followed is a choice too: no change
  const follower = api.sessions.find(s => s.agent === "claude" && s.mode === "chat" && s.account_id === null)!;
  await api.sessionSetAccount(follower.id, "acc-claude");
  expect(follower.account_id).toBeNull();
});

test("a session only takes an account of its own provider, and only a chat session has one", async () => {
  const api = new FakeApi();
  const chat = api.sessions.find(s => s.agent === "claude" && s.mode === "chat")!;
  await expect(api.sessionSetAccount(chat.id, "acc-codex")).rejects.toThrow("the account belongs to another agent");
  const terminal = api.sessions.find(s => s.mode === "terminal")!;
  await expect(api.sessionSetAccount(terminal.id, "acc-claude")).rejects.toThrow("only a chat session");
  await expect(api.sessionSetAccount(chat.id, "nope")).rejects.toThrow("not found: account nope");
});
