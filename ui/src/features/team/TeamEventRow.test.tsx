import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import App from "../../app/App";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { groupTranscript } from "../chat/group";
import { renderWithApi } from "../../test/render";

beforeEach(() => setLanguage("vi"));

const at = (seq: number, event: AgentEvent): TranscriptItem => ({ seq, at: "2026-11-19T10:00:00Z", event });
const call = (seq: number, id: string, tool: string, input: unknown): TranscriptItem =>
  at(seq, { type: "tool_started", id, name: `mcp__ac_team__${tool}`, input });
const done = (seq: number, id: string, output: string, ok = true): TranscriptItem =>
  at(seq, { type: "tool_finished", id, ok, output_preview: output });

/** What a lead's transcript holds after a round of team work (the tools' names as Claude reports them, PROTOCOLS §7). */
const calls = (): TranscriptItem[] => [
  at(1, { type: "user_message", text: "Chia việc đi", attachments: [], steered: false }),
  call(2, "c1", "team_create_worker", { title: "Sửa API", agent: "claude", task: "Sửa lỗi API\nrồi chạy test", edit: true }),
  done(3, "c1", '{"worker":"w1","status":"started"}'),
  call(4, "c2", "team_send", { worker: "w1", text: "Chạy lại test\nrồi báo lại" }),
  done(5, "c2", '{"ok":true}'),
  call(6, "c3", "team_wait", { worker: "w1", timeout_s: 50 }),
  call(7, "c4", "team_wait", { worker: "any" }),
  done(8, "c4", "timed out", false),
  call(9, "c5", "team_status", {}),
  call(10, "c6", "team_stop", { worker: "w1" }),
  at(11, { type: "tool_started", id: "b1", name: "Bash", input: { command: "git status" } }),
];

// S-TEAM-3
test("team_calls_are_their_own_blocks_not_tool_runs", () => {
  const blocks = groupTranscript(calls());
  expect(blocks.map(b => b.kind)).toEqual(["user", "team", "team", "team", "team", "team", "team", "tools"]);
  const create = blocks[1]!;
  expect(create.kind === "team" && create.end?.seq).toBe(3);
  const waiting = blocks[3]!;
  expect(waiting.kind === "team" && waiting.end).toBeNull();
});

// S-TEAM-3
test("each_team_call_is_one_readable_line_with_open", async () => {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  Object.assign(lead, { team: { role: "lead" }, unread: false });
  seed.transcripts[lead.id] = calls();
  seed.sessions.push({ ...lead, id: "worker-a", title: `${lead.creature}-w1`, team: { role: "worker", lead_id: lead.id } });
  seed.transcripts["worker-a"] = [];
  const { user } = renderWithApi(<App />, new FakeApi(seed));
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession(lead.id));
  const log = within(await screen.findByRole("log"));
  const line = async (text: string) => (await log.findByText(text)).closest<HTMLElement>(".team-call")!;

  const create = await line("Tạo Worker 1: Sửa API");
  expect(create).toHaveTextContent("Claude Code · được sửa");
  expect(await line("Nhắn Worker 1: Chạy lại test")).not.toHaveTextContent("rồi báo lại");
  expect(await line("Chờ Worker 1")).toBeInTheDocument();
  const any = await line("Chờ worker bất kỳ");
  expect(any.querySelector(".state-glyph")).toHaveAttribute("data-visual", "fail");
  expect(within(any).queryByRole("button", { name: /^Mở/ })).toBeNull();
  expect(await line("Xem tình hình nhóm")).toBeInTheDocument();
  expect(await line("Dừng Worker 1")).toBeInTheDocument();
  // nothing is printed as raw JSON, and the team calls are not folded into the tool run
  expect(document.querySelector(".tr-list")!.textContent).not.toMatch(/[{}]|mcp__|team_create_worker/);
  expect(document.querySelectorAll(".team-call")).toHaveLength(6);

  await user.click(within(create).getByRole("button", { name: "Mở Worker 1" }));
  expect(useUi.getState().currentSessionId).toBe("worker-a");

  act(() => { useUi.getState().openSession(lead.id); setLanguage("en"); });
  expect(await screen.findByText("Started Worker 1: Sửa API")).toBeInTheDocument();
  expect(screen.getByText("Message to Worker 1: Chạy lại test")).toBeInTheDocument();
  expect(screen.getAllByRole("button", { name: "Open Worker 1" }).length).toBeGreaterThan(0);
});
