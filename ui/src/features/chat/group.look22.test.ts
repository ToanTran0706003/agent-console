import { expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import * as grouping from "./group";

const row = (seq: number, event: object, seconds = seq): TranscriptItem => ({
  seq, at: new Date(Date.UTC(2026, 11, 1, 9, 0, seconds)).toISOString(), event: event as AgentEvent,
});
const start = (seq: number, id: string, agent = true) => row(seq, {
  type: "tool_started", id, name: agent ? "Agent" : "Bash", input: { description: id },
});
const task = (seq: number, id: string, agent = true) => row(seq, {
  type: "task_started", id, description: id, agent_type: agent ? "Explore" : null, background: true,
});
function fold(blocks: grouping.Block[]) {
  expect(typeof grouping.foldSubagentRuns).toBe("function");
  return grouping.foldSubagentRuns(blocks);
}

// S-VI-15, S-CH-12
test("fold_groups_two_or_more_adjacent_subagents", () => {
  const blocks = grouping.groupTranscript([start(1, "a"), task(2, "a"), start(3, "b"), task(4, "b"), start(5, "c"), task(6, "c")]);
  expect(fold(blocks)).toEqual([{ kind: "task-group", tasks: blocks }]);
});

// S-VI-15, S-CH-12
test("fold_leaves_background_commands_and_single_subagents", () => {
  const blocks = grouping.groupTranscript([start(1, "a"), task(2, "a"), start(3, "shell", false), task(4, "shell", false), start(5, "b"), task(6, "b")]);
  const result = fold(blocks);
  expect(result).toHaveLength(3);
  result.forEach((block, i) => expect(block).toBe(blocks[i]));
});

// S-VI-15, S-CH-12
test("fold_keeps_identity_of_unchanged_blocks", () => {
  const blocks = grouping.groupTranscript([start(1, "a"), task(2, "a"), start(3, "b"), task(4, "b"), row(5, { type: "assistant_text", id: "m", text: "done" })]);
  const first = fold(blocks);
  const next = fold([...blocks]);
  expect(next[0]).toBe(first[0]);
  expect(next[1]).toBe(blocks[2]);
  const changed = [...blocks];
  changed[1] = { ...changed[1]! };
  expect(fold(changed)[0]).not.toBe(first[0]);
});

// S-VI-15, S-CH-12
test("task_metadata_uses_latest_usage_step_model_and_original_tool_time", () => {
  const toolRow = start(1, "a");
  const progress = row(4, { type: "task_progress", id: "a", description: "Reading", last_tool: "Grep", usage: { total_tokens: 100, tool_uses: 2, duration_ms: 3000 } });
  const initial = grouping.groupTranscript([toolRow, task(2, "a"), row(3, { type: "task_step", task_id: "a", id: "s", tool: "Read", text: "a.rs", ok: null, model: "claude-haiku-5-5" }), progress]);
  expect(initial[0]).toMatchObject({ usage: { total_tokens: 100 }, model: "claude-haiku-5-5", tool: "Grep", startedAt: toolRow.at, endedAt: null });
  const finished = row(5, { type: "task_finished", id: "a", status: "completed", summary: null, usage: { total_tokens: 250, tool_uses: 3, duration_ms: 4000 } });
  expect(grouping.groupTranscript([toolRow, task(2, "a"), progress, finished])[0]).toMatchObject({ usage: { total_tokens: 250 }, tool: null, startedAt: toolRow.at, endedAt: finished.at });
});

// S-VI-15, S-CH-12
test("task_metadata_falls_back_to_step_and_keeps_usage_when_finish_omits_it", () => {
  const items = [start(1, "a"), task(2, "a"), row(3, { type: "task_progress", id: "a", description: "Reading", usage: { total_tokens: 0, tool_uses: null, duration_ms: null } }), row(4, { type: "task_step", task_id: "a", id: "s", tool: "Read", text: "a.rs", ok: null })];
  expect(grouping.groupTranscript(items)[0]).toMatchObject({ tool: "Read", usage: { total_tokens: 0 } });
  expect(grouping.groupTranscript([...items, row(5, { type: "task_finished", id: "a", status: "completed", summary: null })])[0]).toMatchObject({ tool: null, usage: { total_tokens: 0 } });
});

// S-VI-15, S-CH-12
test("incremental_task_metadata_matches_full_grouping_for_every_prefix", () => {
  const items = [start(1, "a"), task(2, "a"), start(3, "b"), task(4, "b"),
    row(5, { type: "task_step", task_id: "a", id: "s", tool: "Read", text: "a.rs", ok: null, model: "claude-haiku-5-5" }),
    row(6, { type: "task_progress", id: "b", description: "Reading", last_tool: "Grep", usage: { total_tokens: 500, tool_uses: 1, duration_ms: 1000 } }),
    row(7, { type: "task_finished", id: "a", status: "completed", summary: null, usage: { total_tokens: 1000, tool_uses: 2, duration_ms: 4000 } }),
    row(8, { type: "task_finished", id: "b", status: "stopped", summary: null }),
  ];
  let cache: grouping.GroupCache | null = null;
  for (let n = 1; n <= items.length; n++) {
    cache = grouping.groupIncremental(cache, items.slice(0, n), false, null);
    expect(cache.blocks).toEqual(grouping.groupTranscript(items.slice(0, n)));
  }
  expect(cache!.blocks[0]).toMatchObject({ usage: { total_tokens: 1000 }, model: "claude-haiku-5-5", tool: null, endedAt: items[6]!.at });
  expect(cache!.blocks[1]).toMatchObject({ usage: { total_tokens: 500 }, tool: null, endedAt: items[7]!.at });
});

// S-VI-15, S-CH-12
test("exit_clears_current_tool_without_touching_other_launch", () => {
  const items = [row(1, { type: "session_started", agent_ref: "r", model: null, run_id: "old" }), start(2, "old"), task(3, "old"),
    row(4, { type: "task_step", task_id: "old", id: "s", tool: "Read", text: "old.rs", ok: null }),
    row(5, { type: "session_started", agent_ref: "r", model: null, run_id: "new" }), start(6, "new"), task(7, "new"),
    row(8, { type: "task_step", task_id: "new", id: "s2", tool: "Grep", text: "new.rs", ok: null }),
    row(9, { type: "exited", code: 0, run_id: "old" })];
  const cards = grouping.groupTranscript(items).filter(block => block.kind === "task");
  expect(cards[0]).toMatchObject({ status: "stopped", tool: null });
  expect(cards[1]).toMatchObject({ status: "running", tool: "Grep" });
});
