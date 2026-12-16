import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { setLanguage } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { Transcript } from "../../next/Transcript";

beforeEach(() => setLanguage("en"));

// S-VI-15, S-CH-12
test("transcript_renders_one_group_and_keeps_open_row_focus_while_streaming", async () => {
  const { user, container } = renderWithApi(<Transcript sessionId="compact" />);
  let seq = 0;
  const append = (...events: object[]) => act(() => {
    for (const event of events) useTranscript.getState().append("compact", {
      seq: ++seq, at: "2026-12-01T09:00:00Z", event: event as AgentEvent,
    });
  });
  for (const id of ["a", "b"]) append(
    { type: "tool_started", id, name: "Agent", input: { description: `Inspect ${id}` } },
    { type: "task_started", id, description: `Inspect ${id}`, agent_type: "Explore", background: true },
  );
  expect(screen.getByRole("button", { name: /Started 2 subagents/ })).toBeInTheDocument();
  expect(container.querySelectorAll(".task-card")).toHaveLength(0);
  const row = screen.getByRole("button", { name: /Inspect a/ });
  await user.click(row);
  expect(row).toHaveFocus();
  expect(container.querySelectorAll(".task-card")).toHaveLength(1);
  append({ type: "task_step", task_id: "a", id: "step", tool: "Read", text: "streamed.ts", ok: null, model: "claude-haiku-5-5" });
  expect(screen.getByText("streamed.ts")).toBeInTheDocument();
  expect(row).toHaveFocus();
  expect(row).toHaveAttribute("aria-expanded", "true");
  append({ type: "task_finished", id: "a", status: "completed", summary: "Found a", usage: { total_tokens: 2500, tool_uses: 1, duration_ms: 1500 } });
  expect(row).toHaveFocus();
  expect(row).toHaveTextContent("2.5k tokens");
});

// S-VI-15, S-CH-12
test("single_subagent_keeps_card_with_known_duration_and_tokens", () => {
  const { container } = renderWithApi(<Transcript sessionId="single" />);
  act(() => {
    for (const [index, event] of [
      { type: "tool_started", id: "a", name: "Agent", input: { description: "Inspect a" } },
      { type: "task_started", id: "a", description: "Inspect a", agent_type: "Explore", background: true },
      { type: "task_finished", id: "a", status: "completed", summary: null, usage: { total_tokens: 68300, tool_uses: 2, duration_ms: 31000 } },
    ].entries()) useTranscript.getState().append("single", { seq: index + 1, at: "2026-12-01T09:00:00Z", event: event as AgentEvent });
  });
  expect(container.querySelectorAll(".task-card")).toHaveLength(1);
  expect(screen.queryByRole("button", { name: /Started .* subagents/ })).toBeNull();
  expect(container.querySelector(".task-head")).toHaveTextContent("31 seconds");
  expect(container.querySelector(".task-head")).toHaveTextContent("68.3k tokens");
});

// S-VI-15, S-CH-12
test("group_unread_boundary_uses_latest_task_sequence", () => {
  renderWithApi(<Transcript sessionId="unread-group" />);
  act(() => {
    const events: AgentEvent[] = [
      { type: "tool_started", id: "a", name: "Agent", input: {} },
      { type: "task_started", id: "a", description: "Inspect a", agent_type: "Explore", background: true },
      { type: "tool_started", id: "b", name: "Agent", input: {} },
      { type: "task_started", id: "b", description: "Inspect b", agent_type: "Explore", background: true },
    ];
    useTranscript.setState({ bySession: { "unread-group": events.map((event, index) => ({ seq: index + 1, at: "2026-12-01T09:00:00Z", event })) }, lastSeenOnOpen: { "unread-group": 4 } });
  });
  const header = screen.getByRole("button", { name: /Started 2 subagents/ });
  expect(screen.queryByRole("separator", { name: "New" })).toBeNull();
  act(() => useTranscript.getState().append("unread-group", { seq: 5, at: "2026-12-01T09:00:01Z", event: { type: "task_progress", id: "b", description: "Reading" } }));
  const divider = screen.getByRole("separator", { name: "New" });
  expect(divider.nextElementSibling).toContainElement(header);
});
