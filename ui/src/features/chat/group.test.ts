import { beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage, t } from "../../i18n";
import { groupTranscript, noticeText, toolSummary, type Block } from "./group";

beforeEach(() => setLanguage("en"));

// S-VI-8: the core sends the bare key without base/detail variables.
test("notice_base_refresh_failed_reads_as_a_sentence", () => {
  for (const [language, expected] of [
    ["vi", "Không cập nhật được nhánh gốc. Phiên này bắt đầu từ bản đang có trên máy."],
    ["en", "Couldn't update the base branch. This session started from the local copy."],
  ] as const) {
    setLanguage(language);
    const text = noticeText("notice.base_refresh_failed", t);
    expect(text).toBe(expected);
    expect(text).toMatch(/\.$/);
    expect(text).not.toContain("{");
  }
});

let seq = 0;
const at = (event: AgentEvent): TranscriptItem => ({ seq: ++seq, at: "2026-11-17T09:00:00Z", event });
const user = (text: string) => at({ type: "user_message", text, attachments: [], steered: false });
const assistant = (id: string, text: string) => at({ type: "assistant_text", id, text });
const thinking = (id: string) => at({ type: "thinking", id, summary: null });
const tool = (id: string, name: string) => at({ type: "tool_started", id, name, input: {} });
const done = (id: string, ok: boolean) => at({ type: "tool_finished", id, ok, output_preview: "" });
const fileChanged = (id: string, path: string) => at({ type: "file_changed", id, path, kind: "update", diff: null });
const turnDone = () => at({ type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null });
const permReq = (request_id: string) => at({ type: "permission_requested", request_id, tool: "Write", input: {}, reason: null, deadline: "2026-11-17T09:10:00Z" });
const permRes = (request_id: string, decision: "allow" | "deny") =>
  at({ type: "permission_resolved", request_id, decision: decision === "allow" ? { type: "allow" } : { type: "deny", reason: null }, auto: false, app_closed: false });
const tools = (b: Block | undefined) => b as Extract<Block, { kind: "tools" }>;

// S-TEAM-2
test.each([true, false])("step-only task keeps tool_finished fallback (ok=%s)", ok => {
  const started = tool("agent", "Agent");
  const step = at({ type: "task_step", task_id: "agent", id: "step", tool: "Read", text: "file.ts", ok: null });
  const finished = done("agent", ok);
  const blocks = groupTranscript([
    started,
    step,
    finished,
  ]);
  expect(blocks).toHaveLength(1);
  expect(blocks[0]).toMatchObject({ kind: "task", status: ok ? "completed" : "failed", latestSeq: finished.seq });
});

// S-TEAM-2
test("a reused task id creates a new card owned by the new launch", () => {
  const started = (run_id: string) => at({ type: "session_started", agent_ref: "r", model: null, run_id });
  const task = () => at({ type: "task_started", id: "reused", description: "Read files", agent_type: null, background: true });
  const oldStart = started("1");
  const oldTask = task();
  const oldExit = at({ type: "exited", code: 0, run_id: "1" });
  const newStart = started("2");
  const newTask = task();
  const step = at({ type: "task_step", task_id: "reused", id: "call", tool: "Read", text: "file.ts", ok: null });
  const items = [oldStart, oldTask, oldExit, newStart, newTask, step];
  const cards = (blocks: Block[]) => blocks.filter(block => block.kind === "task");
  expect(cards(groupTranscript(items))).toEqual([
    expect.objectContaining({ item: oldTask, status: "stopped", latestSeq: oldExit.seq, steps: [] }),
    expect.objectContaining({ item: newTask, status: "running", latestSeq: step.seq, steps: [
      { id: "call", tool: "Read", text: "file.ts", ok: null },
    ] }),
  ]);
  const newExit = at({ type: "exited", code: 0, run_id: "2" });
  expect(cards(groupTranscript([...items, newExit]))).toEqual([
    expect.objectContaining({ item: oldTask, status: "stopped", latestSeq: oldExit.seq, steps: [] }),
    expect.objectContaining({ item: newTask, status: "stopped", latestSeq: newExit.seq, steps: [
      { id: "call", tool: "Read", text: "file.ts", ok: null },
    ] }),
  ]);
});

// S-TEAM-2
test.each(["exit", "exit then restart", "restart then late exit"])("late steps keep their original card after %s", order => {
  const started = (run_id: string) => at({ type: "session_started", agent_ref: "r", model: null, run_id });
  const task = (id: string) => at({ type: "task_started", id, description: id, agent_type: null, background: true });
  const step = (id: string, ok: boolean | null) => at({ type: "task_step", task_id: "old", id, tool: ok === null ? "Read" : null, text: ok === null ? "file.ts" : "result", ok });
  const items = [started("1"), task("old"), step("call", null)];
  if (order === "restart then late exit") items.push(started("2"), task("new"));
  items.push(at({ type: "exited", code: 0, run_id: "1" }));
  if (order === "exit then restart") items.push(started("2"), task("new"));
  items.push(step("call", true), step("late", null));
  const latestSeq = items[items.length - 1]!.seq;
  const grouped = groupTranscript(items);
  expect(grouped.filter(block => block.kind === "task" && block.id === "old")).toEqual([
    expect.objectContaining({ status: "stopped", latestSeq, steps: [
      { id: "call", tool: "Read", text: "file.ts", ok: true },
      { id: "late", tool: "Read", text: "file.ts", ok: null },
    ] }),
  ]);
  items.push(at({ type: "exited", code: 0, run_id: "2" }));
  expect(groupTranscript(items).filter(block => block.kind === "task" && block.id === "old"))
    .toEqual([expect.objectContaining({ status: "stopped", latestSeq })]);
});

// S-TEAM-2
test("task_steps_stay_inside_their_card", () => {
  const task_id = "toolu_019uNLTzhE7DrZhsZgQxouHY";
  const id = "toolu_01Wkp5GvJcVGFrfmGPEb34HV";
  const before = tool("lead-before", "Read"), after = tool("lead-after", "Read");
  const blocks = groupTranscript([
    before,
    at({ type: "task_started", id: task_id, description: "List files", agent_type: "general-purpose", background: false }),
    at({ type: "task_step", task_id, id, tool: "Bash", text: "ls -la", ok: null }),
    at({ type: "task_step", task_id, id, tool: null, text: "total 77", ok: true }),
    after,
  ]);
  expect(blocks).toMatchObject([
    { kind: "tools", items: [before] },
    { kind: "task", id: task_id, steps: [{ id, tool: "Bash", text: "ls -la", ok: true }] },
    { kind: "tools", items: [after] },
  ]);
  expect(blocks).toHaveLength(3);
  expect(blocks.filter(b => b.kind === "tools").flatMap(b => b.items).some(i => i.event.type === "task_step")).toBe(false);
});

// S-TEAM-2
test("steps arriving first create their card and preserve first appearance and call text", () => {
  const step = (id: string, tool: string | null, text: string, ok: boolean | null) =>
    at({ type: "task_step", task_id: "early", id, tool, text, ok });
  const blocks = groupTranscript([
    tool("early", "PowerShell"),
    step("call", null, "result first", false),
    step("text", null, "Considering files", null),
    step("call", "Read", "orders.ts", null),
    step("call", "Write", "ignored duplicate", null),
    step("call", null, "result", true),
  ]);
  expect(blocks).toHaveLength(1);
  expect(blocks[0]).toMatchObject({ kind: "task", steps: [
    { id: "call", tool: "Read", text: "orders.ts", ok: true },
    { id: "text", tool: null, text: "Considering files", ok: null },
  ] });
  expect(groupTranscript([at({ type: "task_progress", id: "empty", description: "Waiting" })])[0]).toMatchObject({ steps: [] });
});

test("groups consecutive tools with counts", () => {
  const b = groupTranscript([user("hi"), tool("t1", "Bash"), done("t1", true), tool("t2", "Write"), done("t2", false), fileChanged("t3", "a.ts"), assistant("m:0", "ok"), turnDone()]);
  expect(b.map(x => x.kind)).toEqual(["user", "tools", "assistant", "receipt"]);
  expect(b[1]).toMatchObject({ commands: 1, edits: 2, other: 0, failed: 1 });
  expect(toolSummary(tools(b[1]), t)).toBe("Ran 1 command, edited 2 files, 1 failed");
});

test("pairs permission request with resolution", () => {
  const b = groupTranscript([permReq("req-1"), tool("t1", "Write"), permRes("req-1", "allow")]);
  expect(b[0]).toMatchObject({ kind: "permission", request: { event: { request_id: "req-1" } }, resolved: { event: { request_id: "req-1" } } });
  expect(b.map(x => x.kind)).toEqual(["permission", "tools"]);
});

test("a request nobody answered yet has no resolution, and an answer without its request shows nothing", () => {
  const open = groupTranscript([permReq("req-1")]);
  expect(open).toHaveLength(1);
  expect(open[0]).toMatchObject({ kind: "permission" });
  expect((open[0] as Extract<Block, { kind: "permission" }>).resolved).toBeUndefined();
  expect(groupTranscript([permRes("lost", "allow")])).toEqual([]);
});

test("the end of a tool that waited for permission joins the run it started in, so the card sits between two halves of one group", () => {
  const b = groupTranscript([user("go"), tool("t1", "Write"), permReq("r1"), permRes("r1", "allow"), done("t1", true), assistant("m:0", "done")]);
  expect(b.map(x => x.kind)).toEqual(["user", "tools", "permission", "assistant"]);
  expect(tools(b[1]).items.map(i => i.event.type)).toEqual(["tool_started", "tool_finished"]);
  expect(b[1]).toMatchObject({ commands: 0, edits: 1, other: 0, failed: 0 });
  expect(toolSummary(tools(b[1]), t)).toBe("Edited 1 file");
  // a failure that comes late is counted in the group it belongs to
  const failed = groupTranscript([tool("t1", "Write"), permReq("r1"), permRes("r1", "allow"), done("t1", false)]);
  expect(failed[0]).toMatchObject({ kind: "tools", failed: 1 });
});

test("the Windows shell tool is a command, any other tool is a tool, and a file change a tool already reported is not counted twice", () => {
  const b = groupTranscript([tool("a", "PowerShell"), tool("b", "Bash"), tool("c", "Read"), tool("d", "Edit"), fileChanged("d", "x.ts"), tool("e", "MultiEdit"), tool("f", "NotebookEdit")]);
  expect(b).toHaveLength(1);
  expect(b[0]).toMatchObject({ commands: 2, other: 1, edits: 3 });
  expect(toolSummary(tools(b[0]), t)).toBe("Ran 2 commands, edited 3 files, used 1 tool");
});

// S-CH-13
test("a Claude file change (`<tool id>:0`, after the tool finished) belongs to its Edit and is not counted twice", () => {
  const b = groupTranscript([tool("edit", "Edit"), done("edit", true), fileChanged("edit:0", "x.ts"), tool("w", "Write"), done("w", true), fileChanged("w:0", "y.ts")]);
  expect(b).toHaveLength(1);
  expect(b[0]).toMatchObject({ edits: 2 });
  expect(toolSummary(tools(b[0]), t)).toBe("Edited 2 files");
});

test("turn_completed ends a run, thinking and text break it, and rate limits and deltas are invisible", () => {
  const rate = at({ type: "rate_limit", window: "five_hour", used_percent: 3, resets_at: null });
  const delta = at({ type: "assistant_delta", id: "m", delta: "x" });
  const started = at({ type: "session_started", agent_ref: "r", model: null });
  expect(groupTranscript([started, tool("a", "Bash"), rate, delta, done("a", true), turnDone(), tool("b", "Bash")]).map(x => x.kind)).toEqual(["tools", "receipt", "tools"]);
  expect(groupTranscript([tool("a", "Bash"), thinking("m:0"), tool("b", "Bash")]).map(x => x.kind)).toEqual(["tools", "thinking", "tools"]);
  expect(groupTranscript([started, rate, delta, turnDone()])).toMatchObject([{ kind: "receipt", commands: 0, files: 0 }]);
});

test("notices, errors and an exit are lines of their own; the exit is a notice", () => {
  const b = groupTranscript([
    at({ type: "notice", text: "notice.stopped" }),
    at({ type: "error", message: "boom" }),
    at({ type: "exited", code: 3 }),
    user("again"),
    thinking("m:0"),
    assistant("m:1", "text"),
  ]);
  expect(b.map(x => x.kind)).toEqual(["notice", "error", "notice", "user", "thinking", "assistant"]);
});

test("toolSummary joins the parts that are not zero and starts with a capital", () => {
  const block = (commands: number, edits: number, other: number, failed: number): Extract<Block, { kind: "tools" }> => ({ kind: "tools", items: [], commands, edits, other, failed });
  expect(toolSummary(block(0, 2, 0, 0), t)).toBe("Edited 2 files");
  expect(toolSummary(block(0, 0, 3, 1), t)).toBe("Used 3 tools, 1 failed");
  expect(toolSummary(block(0, 0, 0, 2), t)).toBe("2 failed");
  setLanguage("vi");
  expect(toolSummary(block(2, 1, 0, 1), t)).toBe("Đã chạy 2 lệnh, sửa 1 tệp, 1 lỗi");
  expect(toolSummary(block(0, 1, 0, 0), t)).toBe("Sửa 1 tệp");
});

test("a group with nothing to count still has a name", () => {
  const b = groupTranscript([done("lost", true)]);
  expect(toolSummary(tools(b[0]), t)).toBe("Used 1 tool");
});

// S-CH-12
test.each(["Agent", "Task"])("%s stays at its tool start and keeps only the latest progress", name => {
  const blocks = groupTranscript([
    tool("first", "Bash"),
    at({ type: "tool_started", id: "agent", name, input: { description: "Find files", subagent_type: "Explore" } }),
    tool("second", "Read"),
    at({ type: "task_started", id: "agent", description: "Find source files", agent_type: "Explore", background: true }),
    at({ type: "task_progress", id: "agent", description: "Listing files" }),
    done("agent", true),
    at({ type: "task_progress", id: "agent", description: "Reading files" }),
    at({ type: "task_finished", id: "agent", status: "completed", summary: "Found two files" }),
    tool("third", "Read"),
  ]);
  expect(blocks).toMatchObject([
    { kind: "tools", commands: 1, other: 0 },
    { kind: "task", id: "agent", description: "Find source files", agentType: "Explore", background: true, progress: "Reading files", status: "completed", summary: "Found two files" },
    { kind: "tools", commands: 0, other: 2 },
  ]);
});

// S-CH-12: a lifecycle event without an agent type keeps the one the Agent/Task tool named
test("task_started without agent_type keeps the subagent_type of its tool", () => {
  const blocks = groupTranscript([
    at({ type: "tool_started", id: "agent", name: "Agent", input: { description: "Find files", subagent_type: "Explore" } }),
    at({ type: "task_started", id: "agent", description: "Find source files", agent_type: null, background: false }),
  ]);
  expect(blocks).toMatchObject([{ kind: "task", id: "agent", agentType: "Explore" }]);
});

// S-CH-12
test("a background shell takes its tool position and a stopped foreground shell stays grouped", () => {
  const foreground = tool("fg", "Bash");
  const stopped = done("fg", false);
  const start = tool("bg", "PowerShell");
  const blocks = groupTranscript([
    foreground,
    stopped,
    start,
    tool("read", "Read"),
    done("bg", true),
    at({ type: "task_started", id: "bg", description: "Watch logs", agent_type: null, background: true }),
  ], false, start.seq);
  expect(blocks).toMatchObject([
    { kind: "tools", commands: 1, failed: 1, items: [foreground, stopped] },
    { kind: "task", id: "bg", item: start, description: "Watch logs", agentType: null, background: true, status: "running" },
    { kind: "tools", other: 1 },
  ]);
});

// S-CH-12
test("orphan lifecycle events create one task at their first event", () => {
  const progress = at({ type: "task_progress", id: "lost", description: "Reading" });
  expect(groupTranscript([
    progress,
    assistant("m:0", "Meanwhile"),
    at({ type: "task_finished", id: "lost", status: "stopped", summary: null }),
    at({ type: "task_finished", id: "lost-too", status: "failed", summary: null }),
  ])).toMatchObject([
    { kind: "task", id: "lost", item: progress, progress: "Reading", status: "stopped" },
    { kind: "assistant" },
    { kind: "task", id: "lost-too", status: "failed" },
  ]);
});

// S-CH-12: an exit names its own launch, so a late exit of a replaced process ends only that launch's tasks
test("an exited with a run_id stops only the tasks of that run; without one it stops every open task", () => {
  const started = (run_id: string | null) => at({ type: "session_started", agent_ref: "r", model: null, run_id });
  const task = (id: string) => at({ type: "task_started", id, description: id, agent_type: null, background: true });
  const exited = (run_id?: string | null) => at({ type: "exited", code: 0, run_id });
  const status = (blocks: Block[]) => Object.fromEntries(blocks.flatMap(b => b.kind === "task" ? [[b.id, b.status]] : []));
  expect(status(groupTranscript([started("1"), task("old"), started("2"), task("new"), exited("1")])))
    .toEqual({ old: "stopped", new: "running" });
  expect(status(groupTranscript([started("1"), task("old"), started("2"), task("new"), exited("1"), exited("2")])))
    .toEqual({ old: "stopped", new: "stopped" });
  expect(status(groupTranscript([started(null), task("a"), started("2"), task("b"), exited()])))
    .toEqual({ a: "stopped", b: "stopped" });
});

test("noticeText translates keys and leaves any other text alone", () => {
  expect(noticeText("notice.steered", t)).toBe("Steered into the running turn");
  expect(noticeText("Renamed branch a → b", t)).toBe("Renamed branch a → b");
  setLanguage("vi");
  expect(noticeText("notice.stopped", t)).toBe("Đã dừng lượt đang chạy");
});
