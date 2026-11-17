import { expect, test } from "vitest";
import type { AgentCommand } from "../bindings/AgentCommand";
import { FakeApi } from "./fake";
import { FAKE_COMMANDS } from "./fake.commands";

// S-CH-10
test("a Claude chat session offers commands; Codex, a terminal session and a blank one offer none, as in the core", async () => {
  const api = new FakeApi();
  expect(await api.sessionCommands("s-wait")).toEqual(FAKE_COMMANDS); // Claude, chat
  expect(await api.sessionCommands("s-sleep")).toEqual([]); // Codex, terminal
  expect(await api.sessionCommands("s-exit")).toEqual([]); // blank
  api.sessions.find(s => s.id === "s-wait")!.agent = "codex";
  expect(await api.sessionCommands("s-wait")).toEqual([]); // the app-server of Codex has no list
  expect(api.calls.at(-1)).toEqual({ name: "sessionCommands", args: ["s-wait"] });
});

// S-CH-10
test("setCommands is what a new process reports: the next answer is that list, and commands-changed carries it", async () => {
  const api = new FakeApi();
  const seen: unknown[] = [];
  api.on("commands-changed", payload => seen.push(payload));
  const list: AgentCommand[] = [{ name: "greet", description: "Greet someone", argument_hint: "<name>", aliases: [] }];
  api.setCommands("s-wait", list);
  expect(seen).toEqual([{ session_id: "s-wait", commands: list }]);
  expect(await api.sessionCommands("s-wait")).toEqual(list);
  list[0]!.name = "changed"; // what the fake keeps is its own copy
  expect((await api.sessionCommands("s-wait"))[0]!.name).toBe("greet");
  expect(api.calls.some(c => c.name === "setCommands")).toBe(false); // a helper, not a command
});

// S-CH-10
test("an unknown session rejects, and a failure can be made to happen, like every other command", async () => {
  const api = new FakeApi();
  await expect(api.sessionCommands("nope")).rejects.toThrow("not found: session nope");
  api.failNext("sessionCommands", "session service is closed");
  await expect(api.sessionCommands("s-wait")).rejects.toThrow("session service is closed");
});
