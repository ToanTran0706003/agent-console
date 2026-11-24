import type { TaskStatus } from "../../bindings/TaskStatus";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import type { Key } from "../../i18n";

type Translate = (key: Key, vars?: Record<string, string | number>) => string;

export type ToolsBlock = { kind: "tools"; items: TranscriptItem[]; commands: number; edits: number; other: number; failed: number };
export type PermissionBlock = { kind: "permission"; request: TranscriptItem; resolved?: TranscriptItem };
export type QuestionBlock = { kind: "question"; request: TranscriptItem; resolved?: TranscriptItem };
export type TurnDiffBlock = { kind: "turn-diff"; item: TranscriptItem; files: { path: string; added: number | null; removed: number | null }[] };
export type TaskBlock = {
  kind: "task";
  id: string;
  item: TranscriptItem;
  latestSeq: number;
  description: string;
  agentType: string | null;
  background: boolean;
  progress: string | null;
  status: "running" | TaskStatus;
  summary: string | null;
  steps: { id: string; tool: string | null; text: string; ok: boolean | null }[];
};
/** What the transcript shows, in order: one block per bubble, line or card. */
export type Block = { kind: "user" | "assistant" | "thinking" | "notice" | "error" | "unknown"; item: TranscriptItem } | ToolsBlock | PermissionBlock | QuestionBlock | TurnDiffBlock | TaskBlock;

/** Count hunk lines only: headers are not edits, and a hunk's `+++text` is still an added line. */
function lineCounts(diff: string | null): { added: number | null; removed: number | null } {
  if (!diff) return { added: null, removed: null };
  let added = 0, removed = 0, hunk = false, known = false;
  for (const line of diff.split(/\r?\n/)) {
    if (line.startsWith("@@ ")) { hunk = true; known = true; }
    else if (line.startsWith("diff ")) hunk = false;
    else if (hunk && line.startsWith("+")) added++;
    else if (hunk && line.startsWith("-")) removed++;
  }
  return known ? { added, removed } : { added: null, removed: null };
}

/** Shell tools run commands. On Windows Claude calls its shell `PowerShell` (PROTOCOLS §1); Codex's commands arrive as `Bash`. */
const COMMAND_TOOLS = new Set(["Bash", "PowerShell"]);
const EDIT_TOOLS = new Set(["Write", "Edit", "MultiEdit", "NotebookEdit"]);

/**
 * Turns the persisted events into what the chat shows. Tool starts, ends and file changes that follow each other are one
 * `tools` block (counted for its summary); a permission request and its answer are one `permission` block at the request's
 * place, and a question of the agent with its answer one `question` block; the end of a tool whose request came in between joins the block it started in. Session starts, turn ends, rate
 * limits and deltas show nothing (a turn end only closes the run of tools).
 */
export function groupTranscript(items: TranscriptItem[], turnDiffs = false, lastSeen: number | null = null): Block[] {
  const blocks: Block[] = [];
  // A resolution closes every still-open card of its kind and id, even if the id was repeated.
  const asked = new Map<string, PermissionBlock[]>();
  const questions = new Map<string, QuestionBlock[]>();
  const startedIn = new Map<string, ToolsBlock>();
  const tasks = new Map<string, TaskBlock>();
  const closed = new Map<string, TaskBlock>();
  const taskIds = new Set<string>();
  const lifecycleTaskIds = new Set<string>();
  const taskRun = new Map<TaskBlock, string | null>(); // the launch (session_started.run_id) a task began in
  let launch: string | null = null;
  // A shell can become a background task after its tool row has already appeared.
  for (const { event } of items) {
    if (event.type === "task_started" || event.type === "task_progress" || event.type === "task_finished") {
      taskIds.add(event.id);
      lifecycleTaskIds.add(event.id);
    }
    else if (event.type === "task_step") taskIds.add(event.task_id);
  }
  let run: ToolsBlock | null = null; // the tools block still taking items: the last block, nothing else in between
  const changes = new Map<string, TurnDiffBlock["files"][number]>();
  let crossedReadBoundary = false;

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
  const taskAt = (id: string, item: TranscriptItem): TaskBlock => {
    const existing = tasks.get(id);
    if (existing) {
      existing.latestSeq = Math.max(existing.latestSeq, item.seq);
      return existing;
    }
    const block: TaskBlock = {
      kind: "task", id, item, latestSeq: item.seq, description: "", agentType: null, background: false,
      status: "running", progress: null, summary: null, steps: [],
    };
    tasks.set(id, block);
    closed.delete(id);
    taskRun.set(block, launch);
    push(block);
    return block;
  };

  for (const item of items) {
    if (lastSeen !== null && !crossedReadBoundary && item.seq > lastSeen) {
      // Keep unseen tool events from being folded into a run before the divider.
      run = null;
      startedIn.clear();
      crossedReadBoundary = true;
    }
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
      case "exited": {
        // A late exit of a replaced process names its own run and ends only that run's tasks; no run id ends all.
        const ended = e.run_id ?? null;
        for (const task of tasks.values()) {
          if (ended !== null && taskRun.get(task) !== ended) continue;
          if (task.status === "running") {
            task.status = "stopped";
            task.latestSeq = Math.max(task.latestSeq, item.seq);
          }
          tasks.delete(task.id);
          closed.set(task.id, task);
        }
        // fall through to show the process exit as a notice
      }
      case "notice":
        push({ kind: "notice", item });
        break;
      case "error":
        push({ kind: "error", item });
        break;
      case "unknown":
        // Show the row in place while leaving the current tool run and turn state intact.
        blocks.push({ kind: "unknown", item });
        break;
      case "tool_started": {
        if (e.name === "Agent" || e.name === "Task" || taskIds.has(e.id)) {
          const task = taskAt(e.id, item);
          if (e.input && typeof e.input === "object") {
            const input = e.input as Record<string, unknown>;
            if (typeof input.description === "string") task.description = input.description;
            else if (typeof input.command === "string") task.description = input.command;
            if (typeof input.subagent_type === "string") task.agentType = input.subagent_type;
          }
          break;
        }
        const block = current();
        block.items.push(item);
        if (COMMAND_TOOLS.has(e.name)) block.commands++;
        else if (EDIT_TOOLS.has(e.name)) block.edits++;
        else block.other++;
        startedIn.set(e.id, block);
        break;
      }
      case "tool_finished": {
        const task = tasks.get(e.id);
        if (task || taskIds.has(e.id)) {
          // Older transcripts may only have the tool pair. With lifecycle events, the task owns its status.
          if (task && !lifecycleTaskIds.has(e.id)) {
            task.status = e.ok ? "completed" : "failed";
            task.latestSeq = Math.max(task.latestSeq, item.seq);
          }
          break;
        }
        const block = startedIn.get(e.id) ?? current();
        block.items.push(item);
        if (!e.ok) block.failed++;
        break;
      }
      case "task_started": {
        const task = taskAt(e.id, item);
        if (e.description) task.description = e.description;
        if (e.agent_type !== null) task.agentType = e.agent_type; // null: keep what the Agent/Task tool named
        task.background = e.background;
        break;
      }
      case "task_progress":
        taskAt(e.id, item).progress = e.description;
        break;
      case "task_step": {
        const task = tasks.get(e.task_id) ?? closed.get(e.task_id) ?? taskAt(e.task_id, item);
        task.latestSeq = Math.max(task.latestSeq, item.seq);
        const step = task.steps.find(step => step.id === e.id);
        if (step) {
          if (step.tool === null && e.tool !== null) {
            step.tool = e.tool;
            step.text = e.text;
          }
          if (e.ok !== null) step.ok = e.ok;
        } else {
          // Results carry no display text; the call owns the command/file, even if it arrives later.
          task.steps.push({ id: e.id, tool: e.tool, text: e.ok === null || e.tool !== null ? e.text : "", ok: e.ok });
        }
        break;
      }
      case "task_finished": {
        const task = taskAt(e.id, item);
        task.status = e.status;
        task.summary = e.summary;
        break;
      }
      case "file_changed": {
        // A change a tool already reported is not another edit; adapters name it after the tool (`<tool id>:<n>`).
        const owner = startedIn.get(e.id) ?? startedIn.get(e.id.replace(/:\d+$/, ""));
        const block = owner ?? current();
        block.items.push(item);
        if (!owner) block.edits++;
        if (turnDiffs) {
          const counts = lineCounts(e.diff);
          const previous = changes.get(e.path);
          changes.set(e.path, { path: e.path,
            added: previous ? previous.added === null || counts.added === null ? null : previous.added + counts.added : counts.added,
            removed: previous ? previous.removed === null || counts.removed === null ? null : previous.removed + counts.removed : counts.removed,
          });
        }
        break;
      }
      case "permission_requested": {
        const block: PermissionBlock = { kind: "permission", request: item };
        const open = asked.get(e.request_id) ?? [];
        open.push(block);
        asked.set(e.request_id, open);
        push(block);
        break;
      }
      case "permission_resolved": {
        for (const block of asked.get(e.request_id) ?? []) block.resolved = item;
        asked.delete(e.request_id);
        break;
      }
      case "question_asked": {
        const block: QuestionBlock = { kind: "question", request: item };
        const open = questions.get(e.request_id) ?? [];
        open.push(block);
        questions.set(e.request_id, open);
        push(block);
        break;
      }
      case "question_resolved": {
        for (const block of questions.get(e.request_id) ?? []) block.resolved = item;
        questions.delete(e.request_id);
        break;
      }
      case "turn_completed":
        if (changes.size) push({ kind: "turn-diff", item, files: [...changes.values()] });
        changes.clear();
        startedIn.clear();
        run = null;
        break;
      case "session_started":
        changes.clear();
        launch = e.run_id ?? null;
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

/** A notice that starts with `notice.` is an i18n key; any other notice text is shown as it is. */
export function noticeText(text: string, t: Translate): string {
  if (!text.startsWith("notice.")) return text;
  const separator = text.indexOf("|");
  if (separator === -1) return t(text as Key);
  const key = text.slice(0, separator) as Key;
  const translated = t(key, { handle: text.slice(separator + 1) });
  return translated === key ? text : translated;
}

/** Agent errors keep translated UI prose separate from the CLI/OS diagnostic. */
export function agentError(message: string, t: Translate): { title: string; detail: string | null } {
  return message.startsWith("notice.")
    ? { title: noticeText(message, t), detail: null }
    : { title: t("error.agent"), detail: message.trim() || null };
}
