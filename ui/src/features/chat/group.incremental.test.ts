import { expect, test, vi } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { FakeApi } from "../../ipc/fake";
import { groupIncremental, groupTranscript } from "./group";

const user: AgentEvent = { type: "user_message", text: "next", attachments: [], steered: false };
const rows = (...events: AgentEvent[]) => events.map((event, i) => ({ event, seq: i + 1, at: "t" }));

// S-CH-17
test("incremental_grouping_equals_full_for_every_split", () => {
  const seeds = Object.values(new FakeApi().seed.transcripts);
  const example = rows(user, { type: "notice", text: "earlier" }, user, { type: "notice", text: "later" });
  const started: AgentEvent = { type: "task_started", id: "task", description: "Background task", agent_type: null, background: true };
  const finished: AgentEvent = { type: "task_finished", id: "task", status: "completed", summary: null };
  const diff: AgentEvent = { type: "file_changed", id: "edit", path: "a.ts", kind: "edit", diff: "@@ -1 +1 @@\n-a\n+b" };
  const done: AgentEvent = { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null };
  const running = rows(user, started, user, diff, done, finished, user,
    { type: "task_step", task_id: "task", id: "step", tool: "Read", text: "a.ts", ok: true });
  const carriedDiff = rows(user, diff, user, done);
  const promoted = rows(user, { type: "tool_started", id: "task", name: "Bash", input: null }, user, started, finished);
  const lateTool = rows({ type: "tool_started", id: "tool", name: "Read", input: null }, user,
    { type: "tool_finished", id: "tool", ok: false, output_preview: "" });
  for (const items of [...seeds, example, running, carriedDiff, promoted, lateTool]) {
    for (const diffs of [false, true]) {
      for (const boundary of [null, items[Math.floor(items.length / 2)]?.seq ?? null]) {
        for (let split = 0; split <= items.length; split++) {
          const prev = groupIncremental(null, items.slice(0, split), diffs, boundary);
          expect(groupIncremental(prev, items, diffs, boundary).blocks).toEqual(groupTranscript(items, diffs, boundary));
          if (split < items.length) {
            const full = groupIncremental(null, items, diffs, boundary);
            const variants = [
              items.filter((_, index) => index !== split),
              items.map((item, index) => index === split ? { ...item, event: { type: "notice", text: "replacement" } as const } : item),
            ];
            for (const variant of variants) {
              expect(groupIncremental(full, variant, diffs, boundary).blocks, `replacement at ${split}`)
                .toEqual(groupTranscript(variant, diffs, boundary));
            }
          }
        }
      }
    }
  }
  expect(groupIncremental(null, example, false, null).cut).toBe(2);
  expect(groupIncremental(null, running.slice(0, 5), true, null).cut).toBe(0);
});

// S-GL-14
test("append_regroups_tail_only", () => {
  const items = rows(user, { type: "notice", text: "earlier" }, user);
  const earlierEvent = items[1]!.event;
  const read = vi.fn(() => earlierEvent);
  Object.defineProperty(items[1], "event", { get: read });
  const prev = groupIncremental(null, items, false, null);
  read.mockClear();
  const next = groupIncremental(prev, [...items, { seq: 4, at: "t", event: { type: "notice", text: "later" } }], false, null);
  expect(read).not.toHaveBeenCalled();
  expect(next.blocks[0]).toBe(prev.blocks[0]);
});

// S-GL-14
test("appending_to_5000_rows_does_not_compare_the_prefix", () => {
  const lineage = {};
  const source = rows(...Array.from({ length: 5000 }, () => user));
  const reads = vi.fn();
  const items = new Proxy(source, { get(target, key, receiver) {
    if (typeof key === "string" && /^\d+$/.test(key)) reads();
    return Reflect.get(target, key, receiver);
  } });
  const prev = groupIncremental(null, items, false, null, lineage);
  reads.mockClear();
  const next = [...source, { seq: 5001, at: "t", event: user }];
  expect(groupIncremental(prev, next, false, null, lineage).blocks).toEqual(groupTranscript(next));
  expect(reads.mock.calls.length, "old-array index reads for one append").toBeLessThan(5);
});

// S-GL-14
test("a_late_tool_result_does_not_regroup_unrelated_history", () => {
  const lineage = {};
  const items = rows(...Array.from({ length: 5000 }, () => user),
    { type: "tool_started", id: "tool", name: "Read", input: null }, user);
  const first = items[0]!;
  const read = vi.fn(() => user);
  Object.defineProperty(first, "event", { get: read });
  const prev = groupIncremental(null, items, false, null, lineage);
  read.mockClear();
  const next = [...items, { seq: 5003, at: "t", event: { type: "tool_finished", id: "tool", ok: true, output_preview: "" } as const }];
  const result = groupIncremental(prev, next, false, null, lineage);
  expect(read, "late result should reuse blocks before its tool").not.toHaveBeenCalled();
  expect(result.blocks).toEqual(groupTranscript(next));
});

// S-GL-14
test("a_finished_task_step_crossing_cut_only_updates_its_card", () => {
  const items = rows(...Array.from({ length: 5000 }, () => user),
    { type: "task_started", id: "task", description: "Inspect", agent_type: null, background: true },
    { type: "task_step", task_id: "task", id: "read", tool: "Read", text: "file", ok: null },
    { type: "task_finished", id: "task", status: "completed", summary: null }, user);
  const read = vi.fn(() => user);
  Object.defineProperty(items[0]!, "event", { get: read });
  const lineage = {};
  const prev = groupIncremental(null, items, false, null, lineage);
  expect(prev.cut).toBe(5003);
  read.mockClear();
  const next = [...items, { seq: 5005, at: "t", event: { type: "task_step", task_id: "task", id: "read", tool: null, text: "", ok: true } as const }];
  const result = groupIncremental(prev, next, false, null, lineage);
  expect(read, "cross-cut step must not read unrelated history").not.toHaveBeenCalled();
  expect(result.blocks[0]).toBe(prev.blocks[0]);
  expect(result.blocks).toEqual(groupTranscript(next));
  const task = prev.blocks[5000];
  expect(task?.kind === "task" && task.steps[0]?.ok).toBeNull();

  read.mockClear();
  const later = [...next, { seq: 5006, at: "t", event: user }];
  const updated = groupIncremental(result, later, false, null, lineage);
  expect(read, "the following append must still reuse history").not.toHaveBeenCalled();
  expect(updated.blocks[5000]).toBe(result.blocks[5000]);
  expect(updated.blocks).toEqual(groupTranscript(later));
});

const taskStart = (id: string): AgentEvent => ({ type: "task_started", id, description: id, agent_type: "Explore", background: true });
const taskFinish = (id: string): AgentEvent => ({ type: "task_finished", id, status: "completed", summary: "Done" });
// Match the real task endpoint: 50 completed tasks, 18 steps each, and no user-message markers.
const taskOnlyRows = () => rows(...Array.from({ length: 1000 }, (_, i): AgentEvent => i % 20 === 0
  ? taskStart(`old-task-${Math.floor(i / 20)}`)
  : i % 20 === 19 ? taskFinish(`old-task-${Math.floor(i / 20)}`)
  : { type: "task_step", task_id: `old-task-${Math.floor(i / 20)}`, id: `step-${i}`, tool: "Read", text: `file-${i}`, ok: true }));

// S-RS-18
test("task_only_history_reuses_closed_tasks_without_reading_the_old_prefix", () => {
  const items = taskOnlyRows();
  const firstEvent = items[0]!.event;
  const read = vi.fn(() => firstEvent);
  Object.defineProperty(items[0], "event", { get: read });
  const lineage = {};
  const before = groupIncremental(null, items, false, null, lineage);
  read.mockClear();
  const nextItems = [...items, { seq: 1001, at: "t", event: { type: "notice", text: "Only this row is new" } as const }];
  const next = groupIncremental(before, nextItems, false, null, lineage);
  expect(next.blocks[0]).toBe(before.blocks[0]);
  expect(read).not.toHaveBeenCalled();
  expect(next.blocks).toEqual(groupTranscript(nextItems));
});

// S-RS-18: the new task boundary must also preserve the existing chat path at every split.
test("task_only_and_existing_chat_equal_full_grouping_for_every_split", () => {
  const chat = Object.values(new FakeApi().seed.transcripts).find(items => items.some(item => item.event.type === "user_message"));
  expect(chat).toBeDefined();
  for (const items of [taskOnlyRows(), chat!]) {
    const lineage = {};
    for (let split = 0; split <= items.length; split++) {
      const before = groupIncremental(null, items.slice(0, split), false, null, lineage);
      expect(groupIncremental(before, items, false, null, lineage).blocks, `length=${items.length}, split=${split}`)
        .toEqual(groupTranscript(items));
    }
  }
}, 30_000);

// S-RS-18: a late lifecycle row can change an already-completed card before the checkpoint.
test.each<AgentEvent>([
  { type: "task_progress", id: "old-task-0", description: "Late progress" },
  { type: "task_finished", id: "old-task-0", status: "failed", summary: "Late result" },
  taskStart("old-task-0"),
])("late_task_link_regroups_the_prefix ($type)", event => {
  const items = taskOnlyRows();
  const firstEvent = items[0]!.event;
  const read = vi.fn(() => firstEvent);
  Object.defineProperty(items[0], "event", { get: read });
  const lineage = {};
  const before = groupIncremental(null, items, false, null, lineage);
  const original = structuredClone(before.blocks);
  read.mockClear();
  const nextItems = [...items, { seq: 1001, at: "t", event }];
  const next = groupIncremental(before, nextItems, false, null, lineage);
  expect(read).toHaveBeenCalled();
  expect(next.blocks[0]).not.toBe(before.blocks[0]);
  expect(next.blocks).toEqual(groupTranscript(nextItems));
  expect(before.blocks).toEqual(original);
});

// S-RS-18: closed ordinary tools still leave a run that a later tool can extend.
test.each<{ name: string; open: AgentEvent[]; end: AgentEvent }>([
  { name: "permission", open: [{ type: "permission_requested", request_id: "p", tool: "Read", input: {}, reason: null, deadline: "t" }],
    end: { type: "permission_resolved", request_id: "p", decision: { type: "allow" }, auto: false, app_closed: false } },
  { name: "question", open: [{ type: "question_asked", request_id: "q", questions: [], deadline: "t" }],
    end: { type: "question_resolved", request_id: "q", answers: [], auto: false, app_closed: false } },
  { name: "running task", open: [taskStart("held")], end: taskFinish("held") },
  { name: "pending tool", open: [{ type: "tool_started", id: "read", name: "Read", input: null }],
    end: { type: "tool_finished", id: "read", ok: true, output_preview: "done" } },
  { name: "open tool run", open: [{ type: "tool_started", id: "read", name: "Read", input: null },
    { type: "tool_finished", id: "read", ok: true, output_preview: "done" }],
    end: { type: "tool_started", id: "next-read", name: "Read", input: null } },
  { name: "tool owner after a notice", open: [{ type: "tool_started", id: "read", name: "Read", input: null },
    { type: "tool_finished", id: "read", ok: true, output_preview: "done" }, { type: "notice", text: "Between runs" }],
    end: { type: "file_changed", id: "read:1", path: "a.ts", kind: "edit", diff: null } },
])("task_boundary_does_not_cut_open_work ($name)", ({ open, end }) => {
  const items = rows(...open, taskStart("new"), taskFinish("new"));
  const lineage = {};
  const before = groupIncremental(null, items, false, null, lineage);
  expect(before.cut).toBe(0);
  const nextItems = [...items, { seq: items.length + 1, at: "t", event: end }];
  expect(groupIncremental(before, nextItems, false, null, lineage).blocks).toEqual(groupTranscript(nextItems));
});
