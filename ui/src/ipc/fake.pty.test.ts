import { expect, test } from "vitest";
import type { EventPayload } from "./api";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-SE-3
test("available shells are configurable, copied and logged without arguments", async () => {
  const api = new FakeApi();
  expect(await api.terminalAvailableShells()).toEqual({ windows_powershell: true, powershell7: true, git_bash: true, cmd: true });
  api.availableShells.powershell7 = false;
  const result = await api.terminalAvailableShells();
  expect(result.powershell7).toBe(false);
  result.cmd = false;
  expect(api.availableShells.cmd).toBe(true);
  api.failNext("terminalAvailableShells", "probe failed");
  await expect(api.terminalAvailableShells()).rejects.toThrow("probe failed");
  expect(api.calls[0]).toEqual({ name: "terminalAvailableShells", args: [] });
});

// S-SE-3
test("kill all stops seeded and standalone PTYs, returns the count and logs the command", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-sleep")!.state = "working";
  await api.ptyOpen("s-sleep", 80, 24, () => {});
  await api.ptyOpen("s-run:shell", 80, 24, () => {});
  await api.ptyOpen("standalone:shell", 80, 24, () => {});
  const changes: string[] = [];
  api.on("session-changed", s => changes.push(`${s.id}:${s.state}`));
  expect(await api.ptyKillAll()).toBe(3);
  expect(api.calls.at(-1)).toEqual({ name: "ptyKillAll", args: [] });
  expect(await api.ptyList()).toEqual([]);
  expect(api.sessions.find(s => s.id === "s-sleep")?.state).toBe("sleeping");
  expect(api.sessions.find(s => s.id === "s-run")?.state).toBe("working");
  expect(changes).toEqual(["s-sleep:sleeping"]);
  expect(await api.ptyKillAll()).toBe(0);
});

// S-SE-10
test("command checks use configurable known commands and log without launching", async () => {
  const api = new FakeApi();
  expect(await api.appCommandCheck("code")).toBe(true);
  expect(await api.appCommandCheck("cursor")).toBe(true);
  expect(await api.appCommandCheck("missing")).toBe(false);
  api.knownCommands.add("C:\\Editor\\app.exe");
  expect(await api.appCommandCheck("C:\\Editor\\app.exe")).toBe(true);
  expect(api.calls.at(-1)).toEqual({ name: "appCommandCheck", args: ["C:\\Editor\\app.exe"] });
  api.failNext("appCommandCheck", "check unavailable");
  await expect(api.appCommandCheck("code")).rejects.toThrow("check unavailable");
});

test("FakeApi pty echoes writes and can simulate exit", async () => {
  const api = new FakeApi(defaultSeed());
  const got: string[] = [];
  const id = api.sessions[0]!.id;
  await api.ptyOpen(id, 80, 24, d => got.push(d));
  await api.ptyWrite(id, "ls\r");
  expect(got.join("")).toContain("fake shell");
  expect(got.join("")).toContain("ls");
  expect(got.join("")).toContain("\r\n> ");
  const seen: string[] = [];
  api.on("session-changed", s => seen.push(s.state));
  api.ptyExit(id, 1);
  expect(seen).toContain("exited");
});

test("ptyOpen, ptyWrite and ptyResize are commands: logged with their arguments", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-run", 120, 30, () => {});
  await api.ptyWrite("s-run", "a");
  await api.ptyResize("s-run", 100, 25);
  expect(api.calls.map(c => c.name)).toEqual(["ptyOpen", "ptyWrite", "ptyResize"]);
  expect(api.calls[0]!.args.slice(0, 3)).toEqual(["s-run", 120, 30]);
  expect(api.calls[1]!.args).toEqual(["s-run", "a"]);
  expect(api.calls[2]!.args).toEqual(["s-run", 100, 25]);
  api.failNext("ptyOpen", "no such session");
  await expect(api.ptyOpen("s-run", 80, 24, () => {})).rejects.toThrow("no such session");
});

test("ptyExit records the exit like the core, then announces the new state; it is not a command", async () => {
  const api = new FakeApi();
  const order: string[] = [];
  const items: EventPayload["transcript-appended"][] = [];
  api.on("transcript-appended", e => {
    order.push("transcript");
    items.push(e);
  });
  api.on("session-changed", s => order.push(`state:${s.state}`));
  api.ptyExit("s-start", 7);
  // the core appends `exited` first and moves the state after it, so a view that sees the state already has the item
  expect(order).toEqual(["transcript", "state:exited"]);
  expect(items[0]).toMatchObject({ session_id: "s-start", item: { seq: 1, event: { type: "exited", code: 7 } } });
  expect(api.sessions.find(s => s.id === "s-start")!.state).toBe("exited");
  api.ptyExit("s-start", null);
  expect(items[1]).toMatchObject({ item: { seq: 2, event: { type: "exited", code: null } } });
  expect((await api.sessionOpen("s-start")).items.map(i => i.seq)).toEqual([1, 2]);
  expect(api.calls.map(c => c.name)).toEqual(["sessionOpen"]);
});

test("after an exit the dead pty is silent; opening it again starts a fresh shell", async () => {
  const api = new FakeApi();
  const first: string[] = [];
  await api.ptyOpen("s-run", 80, 24, d => first.push(d));
  api.ptyExit("s-run", 0);
  await api.ptyWrite("s-run", "x");
  expect(first.join("")).not.toContain("x\r");
  const second: string[] = [];
  await api.ptyOpen("s-run", 80, 24, d => second.push(d));
  await api.ptyWrite("s-run", "ls\r");
  expect(second.join("")).toContain("fake shell");
  expect(second.join("")).toContain("ls");
  // the old viewer no longer hears anything
  expect(first.join("")).not.toContain("ls");
});

// S-SE-3
test("pty list and kill track running shells; cap only rejects a new shell", async () => {
  const api = new FakeApi();
  api.seed.settings.terminal.max_terminals = 1;
  await api.ptyOpen("s-run", 80, 24, () => {});
  await api.ptyOpen("s-run", 100, 30, () => {});
  expect(await api.ptyList()).toEqual([expect.objectContaining({ id: "s-run", started_at: expect.any(String) })]);
  await expect(api.ptyOpen("s-start", 80, 24, () => {})).rejects.toThrow("Too many terminals open (limit 1). Close one or raise the limit in Settings.");
  await api.ptyKill("s-run");
  expect(await api.ptyList()).toEqual([]);
  await api.ptyOpen("s-start", 80, 24, () => {});
  api.ptyExit("s-start", 0);
  expect(await api.ptyList()).toEqual([]);
});

// S-SE-3
test("a fake terminal without a seeded session can still be listed and killed", async () => {
  const api = new FakeApi();
  await api.ptyOpen("standalone", 80, 24, () => {});
  const first = await api.ptyList();
  await api.ptyOpen("standalone", 100, 30, () => {});
  expect(await api.ptyList()).toEqual(first);
  await api.ptyKill("standalone");
  expect(await api.ptyList()).toEqual([]);
});

// S-RS-4
test("fake_pty_detach_and_lost", async () => {
  const api = new FakeApi(defaultSeed());
  const id = api.sessions[0]!.id;
  const older: string[] = [];
  const newer: string[] = [];
  const first = await api.ptyOpen(id, 80, 24, d => older.push(d));
  const second = await api.ptyOpen(id, 80, 24, d => newer.push(d));
  expect(first.subscription).not.toBeNull();
  expect(second.subscription).not.toBe(first.subscription);
  // the older view's detach comes after the newer view's open: the newer view keeps the output
  await api.ptyDetach(id, first.subscription!);
  await api.ptyWrite(id, "<a>\r");
  expect(newer.join("")).toContain("<a>");
  const lost: number[] = [];
  api.on("pty-lost", ({ subscription }) => {
    if (typeof subscription === "number") lost.push(subscription);
  });
  api.losePty(id);
  expect(lost).toEqual([second.subscription]);
  // the view that lost it gets nothing more; the pty runs on for the next open
  await api.ptyWrite(id, "<b>\r");
  expect(newer.join("")).not.toContain("<b>");
  const again: string[] = [];
  await api.ptyOpen(id, 80, 24, d => again.push(d));
  await api.ptyWrite(id, "<c>\r");
  expect(again.join("")).toContain("<c>");
  expect(api.calls.filter(c => c.name === "ptyDetach").map(c => c.args)).toEqual([[id, first.subscription]]);
});
