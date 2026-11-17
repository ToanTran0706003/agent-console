import type { TranscriptItem } from "../../bindings/TranscriptItem";
import type { Key } from "../../i18n";

type Translate = (key: Key, vars?: Record<string, string | number>) => string;

export type ToolsBlock = { kind: "tools"; items: TranscriptItem[]; commands: number; edits: number; other: number; failed: number };
export type PermissionBlock = { kind: "permission"; request: TranscriptItem; resolved?: TranscriptItem };
export type QuestionBlock = { kind: "question"; request: TranscriptItem; resolved?: TranscriptItem };
/** What the transcript shows, in order: one block per bubble, line or card. */
export type Block = { kind: "user" | "assistant" | "thinking" | "notice" | "error"; item: TranscriptItem } | ToolsBlock | PermissionBlock | QuestionBlock;

/** Shell tools run commands. On Windows Claude calls its shell `PowerShell` (PROTOCOLS §1); Codex's commands arrive as `Bash`. */
const COMMAND_TOOLS = new Set(["Bash", "PowerShell"]);
const EDIT_TOOLS = new Set(["Write", "Edit", "MultiEdit", "NotebookEdit"]);

/**
 * Turns the persisted events into what the chat shows. Tool starts, ends and file changes that follow each other are one
 * `tools` block (counted for its summary); a permission request and its answer are one `permission` block at the request's
 * place, and a question of the agent with its answer one `question` block; the end of a tool whose request came in between joins the block it started in. Session starts, turn ends, rate
 * limits and deltas show nothing (a turn end only closes the run of tools).
 */
export function groupTranscript(items: TranscriptItem[]): Block[] {
  const blocks: Block[] = [];
  const asked = new Map<string, PermissionBlock>();
  const questions = new Map<string, QuestionBlock>();
  const startedIn = new Map<string, ToolsBlock>();
  let run: ToolsBlock | null = null; // the tools block still taking items: the last block, nothing else in between

  const push = (block: Block) => {
    blocks.push(block);
    run = block.kind === "tools" ? block : null;
  };
  const current = (): ToolsBlock => {
    if (run) return run;
    const block: ToolsBlock = { kind: "tools", items: [], commands: 0, edits: 0, other: 0, failed: 0 };
    push(block);
    return block;
  };

  for (const item of items) {
    const e = item.event;
    switch (e.type) {
      case "user_message":
        push({ kind: "user", item });
        break;
      case "assistant_text":
        push({ kind: "assistant", item });
        break;
      case "thinking":
        push({ kind: "thinking", item });
        break;
      case "notice":
      case "exited":
        push({ kind: "notice", item });
        break;
      case "error":
        push({ kind: "error", item });
        break;
      case "tool_started": {
        const block = current();
        block.items.push(item);
        if (COMMAND_TOOLS.has(e.name)) block.commands++;
        else if (EDIT_TOOLS.has(e.name)) block.edits++;
        else block.other++;
        startedIn.set(e.id, block);
        break;
      }
      case "tool_finished": {
        const block = startedIn.get(e.id) ?? current();
        block.items.push(item);
        if (!e.ok) block.failed++;
        break;
      }
      case "file_changed": {
        const owner = startedIn.get(e.id); // a change a tool already reported is not another edit
        const block = owner ?? current();
        block.items.push(item);
        if (!owner) block.edits++;
        break;
      }
      case "permission_requested": {
        const block: PermissionBlock = { kind: "permission", request: item };
        asked.set(e.request_id, block);
        push(block);
        break;
      }
      case "permission_resolved": {
        const block = asked.get(e.request_id);
        if (block) block.resolved = item;
        break;
      }
      case "question_asked": {
        const block: QuestionBlock = { kind: "question", request: item };
        questions.set(e.request_id, block);
        push(block);
        break;
      }
      case "question_resolved": {
        const block = questions.get(e.request_id);
        if (block) block.resolved = item;
        break;
      }
      case "turn_completed":
        run = null;
        break;
      // session_started, rate_limit and assistant_delta are not shown
    }
  }
  return blocks;
}

/** "Ran 3 commands, edited 2 files, 1 failed": the parts that are not zero, the first one with a capital. */
export function toolSummary(b: ToolsBlock, t: Translate): string {
  const parts = [
    b.commands > 0 ? t("tools.ran", { n: b.commands }) : "",
    b.edits > 0 ? t("tools.edited", { n: b.edits }) : "",
    b.other > 0 ? t("tools.used", { n: b.other }) : "",
    b.failed > 0 ? t("tools.failed", { n: b.failed }) : "",
  ].filter(Boolean);
  const text = parts.length > 0 ? parts.join(", ") : t("tools.used", { n: b.items.length });
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** The id of the newest permission request that has no answer yet (A and D answer it), or `undefined`. */
export function pendingRequestId(items: TranscriptItem[] | undefined): string | undefined {
  const answered = new Set<string>();
  for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
    const e = items![i]!.event;
    if (e.type === "permission_resolved") answered.add(e.request_id);
    else if (e.type === "permission_requested" && !answered.has(e.request_id)) return e.request_id;
  }
  return undefined;
}

/** A `Notice` or `Error` text that starts with `notice.` is an i18n key (the core cannot know the language); any other text is shown as it is. */
export function noticeText(text: string, t: Translate): string {
  return text.startsWith("notice.") ? t(text as Key) : text;
}
