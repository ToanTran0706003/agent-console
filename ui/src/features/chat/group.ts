import type { TaskStatus } from "../../bindings/TaskStatus";
import type { TaskUsage } from "../../bindings/TaskUsage";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import type { Key } from "../../i18n";

type Translate = (key: Key, vars?: Record<string, string | number>) => string;

export type GroupCache = { blocks: Block[]; cut: number };

type Checkpoint = {
  blockCount: number;
  launch: string | null;
  crossedReadBoundary: boolean;
  changes: Map<string, TurnDiffBlock["files"][number]>;
  commands: number;
};

type GroupHistory = {
  items: TranscriptItem[];
  turnDiffs: boolean;
  lastSeen: number | null;
  checkpoint: Checkpoint;
  ids: Set<string>;
  taskIndices: Map<string, number>;
  originalTasks: Map<number, TaskBlock>;
  crossesCut: boolean;
  lineage?: object;
};
const histories = new WeakMap<GroupCache, GroupHistory>();
const emptyCheckpoint: Checkpoint = { blockCount: 0, launch: null, crossedReadBoundary: false, changes: new Map(), commands: 0 };

function linkedId(event: TranscriptItem["event"]): string | undefined {
  switch (event.type) {
    case "task_started":
    case "task_progress":
    case "task_finished":
    case "tool_started":
    case "tool_finished":
      return event.id;
    case "task_step":
      return event.task_id;
  }
}

function linksBeforeCut(items: TranscriptItem[], start: number, ids: Set<string>, taskIndices: Map<string, number>): boolean {
  if (!ids.size) return false;
  for (let index = start; index < items.length; index++) {
    const { event } = items[index]!;
    if (event.type === "task_step" && taskIndices.has(event.task_id)) continue;
    const id = linkedId(event);
    if ((id !== undefined && ids.has(id)) ||
        (event.type === "file_changed" && (ids.has(event.id) || ids.has(event.id.replace(/:\d+$/, ""))))) return true;
  }
  return false;
}

export function groupIncremental(prev: GroupCache | null, items: TranscriptItem[], turnDiffs: boolean, lastSeen: number | null, lineage?: object): GroupCache {
  const history = prev && histories.get(prev);
  const append = !!history && lineage !== undefined && lineage === history.lineage && items.length > history.items.length;
  let cut = 0;
  let checkpoint = emptyCheckpoint;
  if (history && prev && history.turnDiffs === turnDiffs && history.lastSeen === lastSeen) {
    if (history.items === items) return prev;
    // Both the old and new suffix can contribute to the prefix. A replacement can remove such a contribution.
    if (prev.cut > 0 && !history.crossesCut &&
        (append || (history.items[prev.cut] === items[prev.cut] && samePrefix(history.items, items, prev.cut)))) {
      if (!linksBeforeCut(items, append ? history.items.length : prev.cut, history.ids, history.taskIndices)) {
        cut = prev.cut;
        checkpoint = history.checkpoint;
      }
    }
  }
  const prefix = cut > 0 ? history : null;
  const grouped = groupItems(items, turnDiffs, lastSeen, cut, checkpoint, prev, true, prefix);
  if (append && prefix && prev) {
    for (const index of prefix.originalTasks.keys()) {
      const previous = prev.blocks[index] as TaskBlock;
      const replayed = grouped.blocks[index] as TaskBlock;
      if (replayed.latestSeq === previous.latestSeq) grouped.blocks[index] = previous;
    }
  }
  const cache = { blocks: grouped.blocks, cut: grouped.cut };
  let ids = cut > 0 ? history!.ids : new Set<string>();
  let taskIndices = prefix?.taskIndices ?? new Map<string, number>();
  const newTasks: [string, number][] = [];
  // IDs shared with an ordinary tool still need a full pass: a late step can promote that tool into a task.
  const ordinaryTools = new Set<string>();
  for (let index = checkpoint.blockCount; index < grouped.checkpoint.blockCount; index++) {
    const block = grouped.blocks[index]!;
    if (block.kind === "task") newTasks.push([block.id, index]);
    if (block.kind === "tools") {
      for (const { event } of block.items) {
        if (event.type === "tool_started" || event.type === "tool_finished") ordinaryTools.add(event.id);
      }
    }
  }
  if (grouped.cut > cut) {
    ids = new Set(ids);
    for (let index = cut; index < grouped.cut; index++) {
      const id = linkedId(items[index]!.event);
      if (id !== undefined) ids.add(id);
    }
  }
  if (newTasks.length || ordinaryTools.size) {
    taskIndices = new Map(taskIndices);
    for (const [id, index] of newTasks) {
      if (!prefix?.ids.has(id) || prefix.taskIndices.has(id)) taskIndices.set(id, index);
    }
    for (const id of ordinaryTools) taskIndices.delete(id);
  }
  histories.set(cache, { items, turnDiffs, lastSeen, checkpoint: grouped.checkpoint, ids, lineage, taskIndices,
    originalTasks: grouped.originalTasks, crossesCut: linksBeforeCut(items, grouped.cut, ids, taskIndices) });
  return cache;
}

function samePrefix(previous: TranscriptItem[], items: TranscriptItem[], cut: number): boolean {
  for (let index = 0; index < cut; index++) {
    if (previous[index] !== items[index]) return false;
  }
  return true;
}

export type ToolsBlock = { kind: "tools"; items: TranscriptItem[]; commands: number; edits: number; other: number; failed: number };
export type ReceiptBlock = { kind: "receipt"; item: TranscriptItem; commands: number; files: number; added: number; removed: number };
export type PermissionBlock = { kind: "permission"; request: TranscriptItem; resolved?: TranscriptItem };
export type QuestionBlock = { kind: "question"; request: TranscriptItem; resolved?: TranscriptItem };
export type TurnDiffBlock = { kind: "turn-diff"; item: TranscriptItem; files: { path: string; added: number | null; removed: number | null; change?: string; diff?: string | null }[] };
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
  usage: TaskUsage | null;
  tool: string | null;
  model: string | null;
  startedAt: string;
  endedAt: string | null;
  steps: { id: string; tool: string | null; text: string; ok: boolean | null }[];
};
export type TaskGroupBlock = { kind: "task-group"; tasks: TaskBlock[] };
/** A lead's call to its team (create, message, wait for, stop a worker): its start, and its end once it came (S-TEAM-3). */
export type TeamBlock = { kind: "team"; item: TranscriptItem; end: TranscriptItem | null };
/** S-CH-2: a finished turn's line under its prompt, with its receipt, and whether the work it folds is open. */
export type FoldBlock = { kind: "fold"; receipt: ReceiptBlock; open: boolean; folds: number };
/** What the transcript shows, in order: one block per bubble, line or card. */
export type Block = { kind: "user" | "assistant" | "thinking" | "notice" | "error" | "limit" | "missing" | "unknown"; item: TranscriptItem } | ToolsBlock | PermissionBlock | QuestionBlock | TurnDiffBlock | TaskBlock | TaskGroupBlock | ReceiptBlock | TeamBlock | FoldBlock;

/** The work of a finished turn: tool runs, thinking, and the agent's text before its answer. */
const FOLDS = new Set<Block["kind"]>(["tools", "thinking", "assistant"]);
const foldLines = new WeakMap<ReceiptBlock, FoldBlock[]>();

/**
 * S-CH-2, as the reference app does: a finished turn (its prompt … its receipt) folds its work behind one line under the
 * prompt that carries the receipt, and `open` (receipt seqs) opens it. The answer (the turn's last text), errors, notices,
 * tasks, team calls, requests and changed files stay. A turn still waiting for the user, or with no prompt, does not fold.
 */
export function foldTurns(blocks: Block[], open: ReadonlySet<number>): Block[] {
  const out: Block[] = [];
  let prompt = -1;
  for (const block of blocks) {
    if (block.kind === "user" && !(block.item.event.type === "user_message" && block.item.event.steered)) prompt = out.length;
    if (block.kind !== "receipt") {
      out.push(block);
      continue;
    }
    const work = prompt < 0 ? [] : out.slice(prompt + 1);
    if (prompt < 0 || work.some(b => (b.kind === "permission" || b.kind === "question") && !b.resolved)) {
      out.push(block);
      prompt = -1;
      continue;
    }
    let answer: Block | undefined;
    for (let i = work.length - 1; i >= 0 && !answer; i--) if (work[i]!.kind === "assistant") answer = work[i];
    const folded = new Set(work.filter(b => b !== answer && FOLDS.has(b.kind)));
    const isOpen = open.has(block.item.seq);
    // the same line object while nothing changed, so the memoised row does not draw again
    const lines = foldLines.get(block) ?? [];
    let line = lines.find(l => l.open === isOpen && l.folds === folded.size);
    if (!line) {
      line = { kind: "fold", receipt: block, open: isOpen, folds: folded.size };
      foldLines.set(block, [...lines, line].slice(-2));
    }
    out.splice(prompt + 1, work.length, line, ...(isOpen ? work : work.filter(b => !folded.has(b))));
    prompt = -1;
  }
  return out;
}

/** How Claude names the tools of the app's team server (PROTOCOLS §7): `mcp__ac_team__team_wait`. Codex reports none of them. */
export const TEAM_TOOL = "mcp__ac_team__";

export function isBackgroundCommand(block: TaskBlock): boolean {
  const source = block.item.event;
  return block.background && block.agentType === null
    && !(source.type === "tool_started" && (source.name === "Agent" || source.name === "Task"));
}

const taskGroups = new WeakMap<TaskBlock, TaskGroupBlock>();

/** Fold after grouping so the incremental history and its checkpoints stay untouched. */
export function foldSubagentRuns(blocks: Block[]): Block[] {
  const result: Block[] = [];
  for (let index = 0; index < blocks.length;) {
    const first = blocks[index]!;
    if (first.kind !== "task" || isBackgroundCommand(first)) {
      result.push(first);
      index++;
      continue;
    }
    const tasks = [first];
    while (++index < blocks.length) {
      const next = blocks[index]!;
      if (next.kind !== "task" || isBackgroundCommand(next)) break;
      tasks.push(next);
    }
    if (tasks.length === 1) result.push(first);
    else {
      let group = taskGroups.get(first);
      if (!group || group.tasks.length !== tasks.length || tasks.some((task, i) => group!.tasks[i] !== task)) {
        group = { kind: "task-group", tasks };
        taskGroups.set(first, group);
      }
      result.push(group);
    }
  }
  return result;
}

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
export const COMMAND_TOOLS = new Set(["Bash", "PowerShell"]);
export const EDIT_TOOLS = new Set(["Write", "Edit", "MultiEdit", "NotebookEdit"]);

/**
 * Turns the persisted events into what the chat shows. Tool starts, ends and file changes that follow each other are one
 * `tools` block (counted for its summary); a permission request and its answer are one `permission` block at the request's
 * place, and a question of the agent with its answer one `question` block; the end of a tool whose request came in between joins the block it started in.
 * Each turn ends with its optional file diff and receipt. Session starts, rate limits and deltas show nothing.
 */
export function groupTranscript(items: TranscriptItem[], turnDiffs = false, lastSeen: number | null = null): Block[] {
  return groupItems(items, turnDiffs, lastSeen).blocks;
}

function groupItems(items: TranscriptItem[], turnDiffs: boolean, lastSeen: number | null,
  start = 0, initial = emptyCheckpoint, prev: GroupCache | null = null, incremental = false, prefix: GroupHistory | null = null) {
  const blocks = prev?.blocks.slice(0, initial.blockCount) ?? [];
  // Restore the checkpoint before replaying the suffix that may have updated a finished card.
  for (const [index, task] of prefix?.originalTasks ?? []) blocks[index] = task;
  const originalTasks = new Map<number, TaskBlock>();
  const taskIndices = new Map<string, number>();
  let cut = start;
  let checkpoint = initial;
  // A resolution closes every still-open card of its kind and id, even if the id was repeated.
  const asked = new Map<string, PermissionBlock[]>();
  const questions = new Map<string, QuestionBlock[]>();
  const startedIn = new Map<string, ToolsBlock>();
  const teamCalls = new Map<string, TeamBlock>();
  const pendingTools = new Set<string>();
  const tasks = new Map<string, TaskBlock>();
  const running = new Set<string>();
  const taskIds = new Set<string>();
  const lifecycleTaskIds = new Set<string>();
  const taskRun = new Map<TaskBlock, string | null>(); // the launch (session_started.run_id) a task began in
  let launch = initial.launch;
  // A shell can become a background task after its tool row has already appeared.
  for (let index = start; index < items.length; index++) {
    const { event } = items[index]!;
    if (event.type === "task_started" || event.type === "task_progress" || event.type === "task_finished") {
      taskIds.add(event.id);
      lifecycleTaskIds.add(event.id);
    }
    else if (event.type === "task_step") taskIds.add(event.task_id);
  }
  let run: ToolsBlock | null = null; // the tools block still taking items: the last block, nothing else in between
  const changes = new Map(initial.changes);
  let commands = initial.commands;
  let crossedReadBoundary = initial.crossedReadBoundary;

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
      usage: null, tool: null, model: null, startedAt: item.at, endedAt: null,
    };
    tasks.set(id, block);
    running.add(id);
    taskRun.set(block, launch);
    taskIndices.set(id, blocks.length);
    push(block);
    return block;
  };

  for (let index = start; index < items.length; index++) {
    const item = items[index]!;
    if (lastSeen !== null && !crossedReadBoundary && item.seq > lastSeen) {
      // Keep unseen tool events from being folded into a run before the divider.
      run = null;
      startedIn.clear();
      pendingTools.clear();
      crossedReadBoundary = true;
    }
    const e = item.event;
    // Keep chat's user-message checkpoint; task-only history needs a boundary without an unrestorable tool run.
    if (incremental && (e.type === "user_message" || (e.type === "task_started" &&
        items[cut]!.event.type !== "user_message" && run === null && !startedIn.size)) &&
        !asked.size && !questions.size && !running.size && !pendingTools.size) {
      cut = index;
      checkpoint = { blockCount: blocks.length, launch, crossedReadBoundary, changes: new Map(changes), commands };
      originalTasks.clear();
    }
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
            task.tool = null;
            task.latestSeq = Math.max(task.latestSeq, item.seq);
          }
          tasks.delete(task.id);
          running.delete(task.id);
        }
        // S-CH-19: the exit of a run whose conversation was missing is part of that row
        if (endsMissing(items, index)) break;
        // fall through to show the process exit as a notice
      }
      case "notice":
        push({ kind: "notice", item });
        break;
      case "error":
        push({ kind: "error", item });
        break;
      case "limit_reached":
        // S-SW-11: the turn the usage limit stopped says so, with when it comes back
        push({ kind: "limit", item });
        break;
      case "conversation_missing":
        // S-CH-19: the saved conversation is gone; the row offers a new one
        push({ kind: "missing", item });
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
        if (e.name.startsWith(TEAM_TOOL)) {
          const call: TeamBlock = { kind: "team", item, end: null };
          teamCalls.set(e.id, call);
          pendingTools.add(e.id);
          push(call);
          break;
        }
        const block = current();
        block.items.push(item);
        if (COMMAND_TOOLS.has(e.name)) { block.commands++; commands++; }
        else if (EDIT_TOOLS.has(e.name)) block.edits++;
        else block.other++;
        startedIn.set(e.id, block);
        pendingTools.add(e.id);
        break;
      }
      case "tool_finished": {
        pendingTools.delete(e.id);
        const task = tasks.get(e.id);
        if (task || taskIds.has(e.id)) {
          // Older transcripts may only have the tool pair. With lifecycle events, the task owns its status.
          if (task && !lifecycleTaskIds.has(e.id)) {
            task.status = e.ok ? "completed" : "failed";
            task.tool = null;
            running.delete(task.id);
            task.latestSeq = Math.max(task.latestSeq, item.seq);
          }
          break;
        }
        const call = teamCalls.get(e.id);
        if (call) {
          call.end = item;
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
      case "task_progress": {
        const task = taskAt(e.id, item);
        task.progress = e.description;
        if (e.usage != null) task.usage = e.usage;
        if (task.status === "running") task.tool = e.last_tool ?? task.steps.at(-1)?.tool ?? task.tool;
        break;
      }
      case "task_step": {
        const index = taskIndices.get(e.task_id) ?? prefix?.taskIndices.get(e.task_id);
        let task = index === undefined ? taskAt(e.task_id, item) : blocks[index] as TaskBlock;
        if (index !== undefined && index < checkpoint.blockCount && !originalTasks.has(index)) {
          originalTasks.set(index, task);
          const copy = { ...task, steps: task.steps.map(step => ({ ...step })) };
          blocks[index] = copy;
          if (tasks.has(task.id)) tasks.set(task.id, copy);
          taskRun.set(copy, taskRun.get(task) ?? null);
          task = copy;
        }
        task.latestSeq = Math.max(task.latestSeq, item.seq);
        if (e.model != null) task.model = e.model;
        if (task.status === "running" && e.tool !== null) task.tool = e.tool;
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
        running.delete(e.id);
        task.summary = e.summary;
        if (e.usage != null) task.usage = e.usage;
        task.tool = null;
        task.endedAt = item.at;
        break;
      }
      case "file_changed": {
        // A change a tool already reported is not another edit; adapters name it after the tool (`<tool id>:<n>`).
        const owner = startedIn.get(e.id) ?? startedIn.get(e.id.replace(/:\d+$/, ""));
        const block = owner ?? current();
        block.items.push(item);
        if (!owner) block.edits++;
        {
          const counts = lineCounts(e.diff);
          const previous = changes.get(e.path);
          changes.set(e.path, { path: e.path,
            change: previous?.change === "add" ? "add" : e.kind,
            diff: previous?.diff && e.diff ? `${previous.diff}\n${e.diff}` : e.diff,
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
        if (turnDiffs && changes.size) push({ kind: "turn-diff", item, files: [...changes.values()] });
        push({ kind: "receipt", item, commands, files: changes.size,
          added: [...changes.values()].reduce((n, file) => n + (file.added ?? 0), 0),
          removed: [...changes.values()].reduce((n, file) => n + (file.removed ?? 0), 0) });
        commands = 0;
        changes.clear();
        startedIn.clear();
        pendingTools.clear();
        run = null;
        break;
      case "session_started":
        changes.clear();
        commands = 0;
        launch = e.run_id ?? null;
        break;
      // session_started, rate_limit and assistant_delta are not shown
    }
  }
  return { blocks, cut, checkpoint, originalTasks };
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

/**
 * S-CH-19: whether the `exited` at `index` ends a run whose conversation was missing: walking back, a
 * `conversation_missing` comes before any `session_started` or earlier exit (a run that could not resume started none).
 */
export function endsMissing(items: TranscriptItem[], index: number): boolean {
  for (let i = index - 1; i >= 0; i--) {
    const type = items[i]!.event.type;
    if (type === "conversation_missing") return true;
    if (type === "session_started" || type === "exited") return false;
  }
  return false;
}

/**
 * S-CH-19: whether the missing conversation at `seq` is still the session's newest word on its conversation: no agent
 * started, no new conversation and no newer missing one since. Only then may its button forget the conversation.
 */
export function missingIsCurrent(items: TranscriptItem[] | undefined, seq: number): boolean {
  for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
    const { seq: at, event } = items![i]!;
    if (at <= seq) return true;
    if (event.type === "session_started" || event.type === "conversation_missing"
      || (event.type === "notice" && event.text === "notice.conversation_new")) return false;
  }
  return true;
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
