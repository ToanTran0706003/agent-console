import { expect, test } from "vitest";
import type { AgentCommand } from "../../bindings/AgentCommand";
import { filterCommands, isExact, slashQuery } from "./slash";

const cmd = (name: string, aliases: string[] = [], description = ""): AgentCommand => ({ name, description, argument_hint: null, aliases });
const names = (list: AgentCommand[]) => list.map(c => c.name);

const COMMANDS = [cmd("shout"), cmd("clear", ["reset", "new"]), cmd("compact"), cmd("context"), cmd("usage", ["cost", "stats"]), cmd("team:ping"), cmd("đơn-hàng"), cmd("code-review", ["review"])];

// S-CH-10
test("only a message that is one slash word asks for a command", () => {
  expect(slashQuery("/")).toBe("");
  expect(slashQuery("/com")).toBe("com");
  expect(slashQuery("/team:pi")).toBe("team:pi");
  expect(slashQuery("/đơn")).toBe("đơn");
  // a space ends the command (the arguments follow), a second slash makes it a path, anything before it makes it a sentence
  for (const text of ["", "hello /x", " /x", "/compact now", "/usr/bin", "//", "/a\nb", "x"]) expect(slashQuery(text), JSON.stringify(text)).toBeNull();
});

// S-CH-10
test("nothing typed after the slash offers every command in the order the agent gave them", () => {
  expect(filterCommands(COMMANDS, "")).toBe(COMMANDS);
});

// S-CH-10
test("what is typed narrows the list: the command typed in full, then names that start with it, then names with it inside, then aliases", () => {
  expect(names(filterCommands(COMMANDS, "co"))).toEqual(["compact", "context", "code-review", "usage"]); // usage by its alias `cost`, last
  expect(names(filterCommands(COMMANDS, "ping"))).toEqual(["team:ping"]); // the part after the colon counts
  expect(names(filterCommands(COMMANDS, "view"))).toEqual(["code-review"]); // inside the name
  expect(names(filterCommands(COMMANDS, "review"))).toEqual(["code-review"]); // its alias, typed in full
  expect(names(filterCommands([cmd("reviewer"), cmd("code-review", ["review"]), cmd("pre-review")], "review"))).toEqual(["code-review", "reviewer", "pre-review"]);
  expect(filterCommands(COMMANDS, "zzz")).toEqual([]);
});

// S-CH-10
test("case and diacritics do not matter, as in the palette (đ is d)", () => {
  expect(names(filterCommands(COMMANDS, "DON"))).toEqual(["đơn-hàng"]);
  expect(names(filterCommands(COMMANDS, "đơn-hàng"))).toEqual(["đơn-hàng"]);
  expect(names(filterCommands([cmd("Compact")], "COMP"))).toEqual(["Compact"]);
  expect(names(filterCommands([cmd("don-hang")], "đơn"))).toEqual(["don-hang"]);
});

// S-CH-10
test("a command is typed in full when its name or one of its aliases is what was typed", () => {
  const usage = COMMANDS.find(c => c.name === "usage")!;
  expect(isExact(usage, "usage")).toBe(true);
  expect(isExact(usage, "COST")).toBe(true);
  expect(isExact(usage, "us")).toBe(false);
  expect(isExact(usage, "")).toBe(false);
});
