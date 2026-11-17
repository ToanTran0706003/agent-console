import type { AgentCommand } from "../bindings/AgentCommand";

const command = (name: string, description: string, argument_hint: string | null = null, aliases: string[] = []): AgentCommand => ({ name, description, argument_hint, aliases });

/** A few of the 59 commands Claude Code reports (PROTOCOLS "Slash commands"), enough for the browser demo and the tests: the project's own first, as the agent lists them. */
export const FAKE_COMMANDS: AgentCommand[] = [
  command("shout", "Reply with the single word OK in upper case (project)"),
  command("greet", "Greet someone by name (project)", "<name>"),
  command("team:ping", "Answer pong (project)"),
  command("clear", "Start a new session with empty context; previous session stays on disk (resumable with /resume)", "[name]", ["reset", "new"]),
  command("compact", "Free up context by summarizing the conversation so far", "<optional custom summarization instructions>"),
  command("context", "Show current context usage"),
  command("model", "Set the AI model for Claude Code", "<model>"),
  command("usage", "Show session cost, plan usage, and what's contributing to your limits", null, ["cost", "stats"]),
];
