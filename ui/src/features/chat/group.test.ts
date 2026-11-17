import { beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage, t } from "../../i18n";
import { groupTranscript, noticeText, toolSummary, type Block } from "./group";

beforeEach(() => setLanguage("en"));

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
  at({ type: "permission_resolved", request_id, decision: decision === "allow" ? { type: "allow" } : { type: "deny", reason: null }, auto: false });
const tools = (b: Block | undefined) => b as Extract<Block, { kind: "tools" }>;

test("groups consecutive tools with counts", () => {
  const b = groupTranscript([user("hi"), tool("t1", "Bash"), done("t1", true), tool("t2", "Write"), done("t2", false), fileChanged("t3", "a.ts"), assistant("m:0", "ok"), turnDone()]);
  expect(b.map(x => x.kind)).toEqual(["user", "tools", "assistant"]);
  expect(b[1]).toMatchObject({ commands: 1, edits: 2, other: 0, failed: 1 });
  expect(toolSummary(tools(b[1]), t)).toBe("Ran 1 commands, edited 2 files, 1 failed");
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
  expect(toolSummary(tools(b[1]), t)).toBe("Edited 1 files");
  // a failure that comes late is counted in the group it belongs to
  const failed = groupTranscript([tool("t1", "Write"), permReq("r1"), permRes("r1", "allow"), done("t1", false)]);
  expect(failed[0]).toMatchObject({ kind: "tools", failed: 1 });
});

test("the Windows shell tool is a command, any other tool is a tool, and a file change a tool already reported is not counted twice", () => {
  const b = groupTranscript([tool("a", "PowerShell"), tool("b", "Bash"), tool("c", "Read"), tool("d", "Edit"), fileChanged("d", "x.ts"), tool("e", "MultiEdit"), tool("f", "NotebookEdit")]);
  expect(b).toHaveLength(1);
  expect(b[0]).toMatchObject({ commands: 2, other: 1, edits: 3 });
  expect(toolSummary(tools(b[0]), t)).toBe("Ran 2 commands, edited 3 files, used 1 tools");
});

test("turn_completed ends a run, thinking and text break it, and rate limits and deltas are invisible", () => {
  const rate = at({ type: "rate_limit", window: "five_hour", used_percent: 3, resets_at: null });
  const delta = at({ type: "assistant_delta", id: "m", delta: "x" });
  const started = at({ type: "session_started", agent_ref: "r", model: null });
  expect(groupTranscript([started, tool("a", "Bash"), rate, delta, done("a", true), turnDone(), tool("b", "Bash")]).map(x => x.kind)).toEqual(["tools", "tools"]);
  expect(groupTranscript([tool("a", "Bash"), thinking("m:0"), tool("b", "Bash")]).map(x => x.kind)).toEqual(["tools", "thinking", "tools"]);
  expect(groupTranscript([started, rate, delta, turnDone()])).toEqual([]);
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
  expect(toolSummary(block(2, 1, 0, 1), t)).toBe("Đã chạy 2 lệnh, sửa 1 file, 1 lỗi");
  expect(toolSummary(block(0, 1, 0, 0), t)).toBe("Sửa 1 file");
});

test("a group with nothing to count still has a name", () => {
  const b = groupTranscript([done("lost", true)]);
  expect(toolSummary(tools(b[0]), t)).toBe("Used 1 tools");
});

test("noticeText translates keys and leaves any other text alone", () => {
  expect(noticeText("notice.steered", t)).toBe("Steered into the running turn");
  expect(noticeText("Renamed branch a → b", t)).toBe("Renamed branch a → b");
  setLanguage("vi");
  expect(noticeText("notice.stopped", t)).toBe("Đã dừng lượt đang chạy");
});
