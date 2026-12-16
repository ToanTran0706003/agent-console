// M28-T03: a quiet transcript. Each tool call is one plain row that opens on its own; a finished turn folds its work
// behind one line under the prompt; the running step's clock and name read right.
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import chatCss from "./chat.css?raw";
import { groupTranscript, type ToolsBlock } from "./group";
import { LiveActivity } from "./HintLine";
import { ToolRunGroup } from "./ToolRunGroup";
import { Transcript } from "../../next/Transcript";

beforeEach(() => setLanguage("en"));
afterEach(() => setLanguage("en"));

let seq = 0;
const at = (second: number) => `2026-12-08T09:00:${String(second).padStart(2, "0")}Z`;
const item = (event: AgentEvent, second = 0): TranscriptItem => ({ seq: ++seq, at: at(second), event });
const start = (id: string, name: string, input: unknown, second = 0) => item({ type: "tool_started", id, name, input }, second);
const end = (id: string, ok: boolean, output_preview: string, second = 0) => item({ type: "tool_finished", id, ok, output_preview }, second);
const user = (text: string) => item({ type: "user_message", text, attachments: [], steered: false });
const says = (id: string, text: string) => item({ type: "assistant_text", id, text });
const done = (duration_ms: number | null) => item({ type: "turn_completed", duration_ms, input_tokens: 12000, output_tokens: 400, cost_usd: null });
const tools = (...items: TranscriptItem[]) => groupTranscript(items).find(b => b.kind === "tools") as ToolsBlock;

function show(items: TranscriptItem[], sessionId = "s-quiet") {
  const view = renderWithApi(<Transcript sessionId={sessionId} />);
  act(() => useTranscript.getState().load(sessionId, items));
  return view;
}

// S-CH-2
test("tool_call_is_one_plain_row", () => {
  renderWithApi(<ToolRunGroup block={tools(start("a", "Bash", { command: "dotnet test --filter Orders" }), end("a", true, "Passed: 12", 4))} />);
  const row = screen.getByRole("button", { name: /^Run dotnet test --filter Orders/ });
  expect(row).toHaveAttribute("aria-expanded", "false");
  expect(row).toHaveTextContent("4 seconds");
  expect(row.querySelector(".i")).not.toBeNull();
  expect(document.querySelector(".tg-head")).toBeNull();
  // no box: no border, fill or radius around a run of tool calls; rows in the transcript's own sans size
  expect(chatCss).not.toMatch(/\.tr-tools:not\(\.task-card\)\s*\{[^}]*border:/);
  expect(chatCss).toMatch(/\.tg-line(?:, [.\w-]+)*\s*\{[^}]*min-height:\s*28px/);
  expect(chatCss).toMatch(/\.tr-tools, \.tr-think\s*\{[^}]*font-size:\s*var\(--chat-size, 14px\)/);
});

// S-CH-2
test("open_row_shows_its_output_and_duration", () => {
  renderWithApi(<ToolRunGroup block={tools(start("a", "Bash", { command: "npm test" }), end("a", true, "Tests: 14 passed\nTime: 3.1 s", 4))} />);
  expect(screen.queryByText(/Tests: 14 passed/)).toBeNull();
  const row = screen.getByRole("button", { name: /^Run npm test/ });
  fireEvent.click(row);
  expect(row).toHaveAttribute("aria-expanded", "true");
  expect(document.querySelector(".tg-out")?.textContent).toBe("Tests: 14 passed\nTime: 3.1 s");
  expect(screen.getByText("Took 4 seconds")).toBeInTheDocument();
});

// S-CH-2
test("failed_row_stays_open_with_its_error", () => {
  renderWithApi(<ToolRunGroup block={tools(start("a", "Bash", { command: "flutter test" }), end("a", false, "Expected: 197458\n  Actual: 197458.56", 2))} />);
  const row = screen.getByRole("button", { name: /^Run flutter test/ });
  expect(row).toHaveAttribute("aria-expanded", "true");
  expect(document.querySelector(".tg-row.failed .tg-out")?.textContent).toBe("Expected: 197458\n  Actual: 197458.56");
});

// S-CH-2
test("edit_rows_translate_their_change_word", () => {
  setLanguage("vi");
  renderWithApi(<ToolRunGroup block={tools(item({ type: "file_changed", id: "c:0", path: "lib\\order_total.dart", kind: "modify", diff: "@@ -1 +1 @@\n-a\n+b" }),
    item({ type: "file_changed", id: "c:1", path: "docs/new.md", kind: "add", diff: null }))} />);
  expect(screen.getByRole("button", { name: /^Sửa order_total\.dart/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Tạo new\.md/ })).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/modify|add/);
});

const longTurn = () => [
  user("Fix the rounding"),
  item({ type: "thinking", id: "th", summary: "Check the totals first" }),
  says("m1", "I will read the code first."),
  start("r", "Read", { file_path: "lib/order_total.dart" }), end("r", true, "double total()", 1),
  start("b", "Bash", { command: "flutter test" }, 2), end("b", true, "All tests passed!", 9),
  says("m2", "Done: totals round like the API."),
  done(63000),
];

// S-CH-2, S-VI-5
test("finished_turn_folds_behind_one_line_under_the_prompt", () => {
  show(longTurn());
  const line = screen.getByRole("button", { name: /^Worked for 1 minute 3 seconds/ });
  expect(line).toHaveAttribute("aria-expanded", "false");
  // the line sits right under the prompt; the answer stays, the work folds
  const anchors = [...document.querySelectorAll("[data-transcript-row]")];
  expect(anchors[1]).toContainElement(line);
  expect(screen.getByText("Done: totals round like the API.")).toBeInTheDocument();
  expect(screen.queryByText("I will read the code first.")).toBeNull();
  expect(screen.queryByRole("button", { name: /^Run flutter test/ })).toBeNull();
  expect(screen.queryByText("Thought")).toBeNull();
  // the receipt's facts ride on the line, not at the end of the turn
  expect(line.parentElement).toHaveTextContent("1 command");
  expect(document.querySelector(".turn-receipt")).toBeNull();
  fireEvent.click(line);
  expect(line).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByText("I will read the code first.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Run flutter test/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Thought/ })).toBeInTheDocument();
});

// S-CH-2
test("fold_line_reads_in_vietnamese", () => {
  setLanguage("vi");
  show(longTurn());
  expect(screen.getByRole("button", { name: /^Đã làm 1 phút 3 giây/ })).toBeInTheDocument();
});

// S-CH-2
test("running_turn_shows_every_step_live", () => {
  show(longTurn().slice(0, -2));
  expect(screen.queryByRole("button", { name: /^Worked for/ })).toBeNull();
  expect(screen.getByText("I will read the code first.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Read order_total\.dart/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Run flutter test/ })).toBeInTheDocument();
});

// S-CH-2
test("turn_waiting_for_the_user_does_not_fold", () => {
  show([user("Push it"), says("m1", "I will push."),
    item({ type: "permission_requested", request_id: "q1", tool: "Bash", input: { command: "git push" }, reason: null, deadline: "2099-01-01T00:00:00Z" }),
    start("b", "Bash", { command: "git status" }), end("b", true, "clean"), done(5000)]);
  expect(screen.queryByRole("button", { name: /^Worked for/ })).toBeNull();
  expect(screen.getByRole("button", { name: /^Run git status/ })).toBeInTheDocument();
});

// S-CH-2
test("empty_thinking_line_is_not_shown", () => {
  show([user("Hi"), item({ type: "thinking", id: "th", summary: null }), says("m1", "Hello")]);
  expect(screen.getByText("Hello")).toBeInTheDocument();
  expect(screen.queryByText("Thought")).toBeNull();
});

// S-VI-5
test("step_clock_counts_hours", () => {
  const started = new Date(Date.now() - (3723 * 1000 + 500)).toISOString();
  renderWithApi(<LiveActivity sessionId="s-clock" />);
  act(() => useTranscript.getState().load("s-clock", [{ seq: 1, at: started, event: { type: "tool_started", id: "b", name: "Bash", input: { command: "npm test" } } }]));
  expect(document.querySelector(".prompt-elapsed")?.textContent).toBe("1:02:03");
});

// S-VI-5
test("running_step_has_a_readable_name", () => {
  renderWithApi(<LiveActivity sessionId="s-team" />);
  act(() => useTranscript.getState().load("s-team", [{ seq: 1, at: new Date().toISOString(),
    event: { type: "tool_started", id: "w", name: "mcp__ac_team__team_wait", input: { worker: "any", timeout_s: 50 } } }]));
  const line = document.querySelector(".prompt-activity")!;
  expect(line).toHaveTextContent("Waiting for any worker");
  expect(line.textContent).not.toMatch(/mcp__/);
});
