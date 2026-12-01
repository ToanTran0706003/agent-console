import { act, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import type { TaskBlock } from "./group";

const startedAt = "2026-12-01T09:00:00.000Z";
function task(id: string, extra: Partial<TaskBlock> = {}): TaskBlock {
  return {
    kind: "task", id, item: { seq: Number(id), at: startedAt, event: { type: "tool_started", id, name: "Agent", input: {} } } as TranscriptItem,
    latestSeq: Number(id), description: `Read source ${id}`, agentType: "Explore", background: true,
    progress: null, status: "running", summary: null, steps: [], usage: null, tool: null, model: null,
    startedAt, endedAt: null, ...extra,
  };
}

beforeEach(() => {
  setLanguage("en");
  vi.spyOn(Date, "now").mockReturnValue(Date.parse(startedAt) + 31000);
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

// S-VI-15
test("group_header_counts_running_time_and_tokens", async () => {
  const { TaskGroup } = await import("./TaskGroup");
  const tasks = [task("1", { usage: { total_tokens: 68300, tool_uses: 1, duration_ms: 30000 } }), task("2", { usage: { total_tokens: 169400, tool_uses: 2, duration_ms: 31000 } })];
  const { user } = renderWithApi(<TaskGroup block={{ kind: "task-group", tasks }} />);
  const header = screen.getByRole("button", { name: /Started 2 subagents/ });
  expect(header).toHaveTextContent("2 running");
  expect(header).toHaveTextContent("31 seconds");
  expect(header).toHaveTextContent("237.7k tokens");
  expect(header).toHaveAttribute("aria-expanded", "true");
  await user.click(header);
  expect(header).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("button", { name: /Read source 1/ })).toBeNull();
});

// S-VI-15
test("group_header_drops_missing_numbers", async () => {
  const { TaskGroup } = await import("./TaskGroup");
  const tasks = [task("1", { status: "completed" }), task("2", { status: "failed" })];
  renderWithApi(<TaskGroup block={{ kind: "task-group", tasks }} />);
  const header = screen.getByRole("button", { name: /Started 2 subagents/ });
  expect(header).toHaveTextContent("1 done");
  expect(header).toHaveTextContent("1 failed");
  expect(header).not.toHaveTextContent(/tokens|\d+ seconds?\b|running/);
});

// S-VI-15
test("row_shows_model_tool_and_tokens", async () => {
  const { TaskGroup } = await import("./TaskGroup");
  renderWithApi(<TaskGroup block={{ kind: "task-group", tasks: [task("1", { model: "claude-haiku-5-5", tool: "Read", usage: { total_tokens: 68300, tool_uses: null, duration_ms: null } }), task("2")] }} />);
  const row = screen.getByRole("button", { name: /Read source 1/ });
  expect(within(row).getByText("Haiku 5.5")).toBeInTheDocument();
  expect(within(row).getByText("Read")).toBeInTheDocument();
  expect(row).toHaveTextContent("68.3k tokens");
  expect(row.querySelector('.state-glyph[data-visual="work"]')).toBeInTheDocument();
});

// S-VI-15, S-CH-12
test("row_opens_its_card_with_keyboard", async () => {
  const { TaskGroup } = await import("./TaskGroup");
  const { user } = renderWithApi(<TaskGroup block={{ kind: "task-group", tasks: [task("1", { steps: [{ id: "s", tool: "Read", text: "only-first.ts", ok: null }] }), task("2", { steps: [{ id: "s2", tool: "Read", text: "only-second.ts", ok: null }] })] }} />);
  const row = screen.getByRole("button", { name: /Read source 1/ });
  row.focus();
  await user.keyboard("{Enter}");
  expect(row).toHaveFocus();
  expect(row).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByText("only-first.ts")).toBeInTheDocument();
  expect(screen.queryByText("only-second.ts")).toBeNull();
  await user.keyboard(" ");
  expect(row).toHaveFocus();
  expect(row).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByText("only-first.ts")).toBeNull();
});

// S-VI-15
test("format_tokens_vi_and_en", async () => {
  const { formatTokens } = await import("./TaskGroup");
  expect(formatTokens(999, "en")).toBe("999");
  expect(formatTokens(999, "vi")).toBe("999");
  expect(formatTokens(68300, "vi")).toBe("68,3k");
  expect(formatTokens(68300, "en")).toBe("68.3k");
  expect(formatTokens(1200000, "vi")).toBe("1,2M");
  expect(formatTokens(1200000, "en")).toBe("1.2M");
  expect.soft(formatTokens(999950, "vi")).toBe("1M");
  expect.soft(formatTokens(999950, "en")).toBe("1M");
  expect(formatTokens(0, "en")).toBe("0");
});

// S-VI-15
test("model_short_name", async () => {
  const { modelShortName } = await import("./TaskGroup");
  expect(modelShortName("claude-haiku-5-5")).toBe("Haiku 5.5");
  expect(modelShortName("claude-sonnet-4-5")).toBe("Sonnet 4.5");
  expect.soft(modelShortName("claude-fable-5-2")).toBe("Fable 5.2");
  expect.soft(modelShortName("claude-sonnet-4-5-20250929")).toBe("Sonnet 4.5");
  expect.soft(modelShortName("claude-sonnet-4-20250514")).toBe("Sonnet 4");
  expect(modelShortName("my-model-v1")).toBe("my-model-v1");
  expect(modelShortName("gpt-6.2-sol")).toBe("gpt-6.2-sol");
});

// S-VI-15
test("group_time_ticks_only_while_running_and_stops_at_last_end", async () => {
  vi.restoreAllMocks();
  vi.useFakeTimers();
  vi.setSystemTime(new Date(Date.parse(startedAt) + 31000));
  const { TaskGroup } = await import("./TaskGroup");
  const tasks = [task("1"), task("2")];
  const { rerender } = renderWithApi(<TaskGroup block={{ kind: "task-group", tasks }} />);
  const header = screen.getByRole("button", { name: /Started 2 subagents/ });
  expect(header).toHaveTextContent("31 seconds");
  act(() => vi.advanceTimersByTime(1000));
  expect(header).toHaveTextContent("32 seconds");
  rerender(<TaskGroup block={{ kind: "task-group", tasks: tasks.map((item, index) => ({ ...item, status: "completed", endedAt: new Date(Date.parse(startedAt) + (index + 1) * 20000).toISOString() })) }} />);
  expect(header).toHaveTextContent("40 seconds");
  act(() => vi.advanceTimersByTime(10000));
  expect(header).toHaveTextContent("40 seconds");
});

// S-VI-15
test("known_zero_tokens_are_shown_and_ended_rows_hide_the_current_tool", async () => {
  const { TaskGroup } = await import("./TaskGroup");
  renderWithApi(<TaskGroup block={{ kind: "task-group", tasks: [task("1", { status: "completed", tool: "Read", usage: { total_tokens: 0, tool_uses: null, duration_ms: null } }), task("2", { status: "stopped" })] }} />);
  const header = screen.getByRole("button", { name: /Started 2 subagents/ });
  expect(header).toHaveTextContent("0 tokens");
  expect(header).toHaveTextContent("1 stopped");
  expect(within(screen.getByRole("button", { name: /Read source 1/ })).queryByText("Read")).toBeNull();
});
