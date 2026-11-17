import type { AgentCommand } from "../../bindings/AgentCommand";
import { fold } from "../palette/search";

/**
 * What follows the slash when the whole message is one slash word, or `null`. Only the first word of a message can be a
 * command: a space ends it (the arguments follow), a second slash makes it a path, anything before it a sentence.
 */
export function slashQuery(text: string): string | null {
  return /^\/[^\s/]*$/.test(text) ? text.slice(1) : null;
}

/** `true` when `query` is a whole name of `command`, or one of its aliases. Case and diacritics do not matter. */
export function isExact(command: AgentCommand, query: string): boolean {
  const q = fold(query);
  return [command.name, ...command.aliases].some(name => fold(name) === q);
}

/**
 * The commands to offer for what has been typed after the slash, best first: the one typed in full, then the names that
 * start with it, then the names that have it inside (`ping` finds `team:ping`), then the aliases that have it. Within a
 * group the agent's order stays. Nothing typed: all of them, as given. Case and diacritics do not matter (`fold`, as in
 * the palette). The description is not searched: it would find nearly everything.
 */
export function filterCommands(commands: AgentCommand[], query: string): AgentCommand[] {
  const q = fold(query);
  if (q === "") return commands;
  const rank = (c: AgentCommand): number => {
    const name = fold(c.name);
    if (isExact(c, query)) return 0;
    if (name.startsWith(q)) return 1;
    if (name.includes(q)) return 2;
    return c.aliases.some(alias => fold(alias).includes(q)) ? 3 : 4;
  };
  return commands
    .map((command, i) => ({ command, i, rank: rank(command) }))
    .filter(x => x.rank < 4)
    .sort((a, b) => a.rank - b.rank || a.i - b.i)
    .map(x => x.command);
}
