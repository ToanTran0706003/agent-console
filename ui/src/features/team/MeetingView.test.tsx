import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { TeamTile } from "./TeamTile";
import { setLanguage } from "../../i18n";
import * as grouping from "../chat/group";

afterEach(() => vi.restoreAllMocks());

test("tile_footer_shows_24_hour_local_time_in_both_languages", () => {
  const updatedAt = new Date(2026, 10, 19, 10, 0).toISOString();
  const { container } = renderWithApi(<TeamTile member={{ key: "worker", kind: "worker", label: "Worker", title: "Work", needsYou: false, status: "running" }} index={0} updatedAt={updatedAt} onSelect={() => {}} />);
  for (const language of ["vi", "en"] as const) {
    act(() => setLanguage(language));
    expect(container.querySelector(".team-tile-foot time")).toHaveTextContent("10:00");
  }
});

async function ready({ team = true, workers = 2, tasks = true, onWorker = false, liveLead = false, oldRunningTask = false, historyRows = undefined as TranscriptItem[] | undefined } = {}) {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  lead.team = team ? { role: "lead" } : null;
  lead.unread = false;
  const items: TranscriptItem[] = [{ seq: 1, at: "2026-11-19T10:00:00Z", event: { type: "task_started", id: "sub", description: "Inspect all files", agent_type: "Explore", background: true } },
    ...Array.from({ length: 5 }, (_, i): TranscriptItem => ({ seq: i + 2, at: `2026-11-19T10:00:0${i + 1}Z`, event: { type: "task_step", task_id: "sub", id: `step${i}`, tool: "Read", text: `file${i}.ts`, ok: true } })),
    { seq: 7, at: "2026-11-19T10:00:06Z", event: { type: "task_finished", id: "sub", status: "completed", summary: "All inspected" } }];
  seed.transcripts[lead.id] = historyRows ?? (oldRunningTask ? [...items.slice(0, -1), ...Array.from({ length: 205 }, (_, i): TranscriptItem => ({
    seq: i + 7, at: "2026-11-19T10:01:00Z", event: { type: "notice", text: String(i) },
  }))] : tasks ? items : []);
  for (let i = 0; i < workers; i++) {
    const id = `worker${i}`;
    seed.sessions.push({ ...lead, id, title: `Worker ${i}`, team: { role: "worker", lead_id: lead.id }, state: i === 1 ? "needs_permission" : "working", created_at: `2026-11-19T09:00:0${i}Z` });
    seed.transcripts[id] = [];
  }
  const api = new FakeApi(seed);
  if (liveLead) {
    const open = api.sessionOpen.bind(api);
    api.sessionOpen = async (id, limit) => {
      const page = await open(id, limit);
      if (id === lead.id) api.emit("transcript-appended", {
        session_id: id, item: { seq: 8, at: "2026-11-19T10:00:07Z", event: { type: "notice", text: "Live update" } },
      });
      return page;
    };
  }
  const rendered = renderWithApi(<App />, api);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => {
    useUi.getState().openSession(onWorker ? "worker0" : lead.id);
  });
  await screen.findByTestId("chat-body");
  return { ...rendered, lead, api };
}

const strip = () => document.querySelector<HTMLElement>(".team-strip")!;

// S-RS-18
test("lead_append_reuses_earlier_task_blocks", async () => {
  const whole = vi.spyOn(grouping, "groupTranscript");
  const incremental = vi.spyOn(grouping, "groupIncremental");
  const rows: TranscriptItem[] = Array.from({ length: 1000 }, (_, i) => ({
    seq: i + 1, at: "2026-11-19T10:00:00Z", event: i % 20 === 0
      ? { type: "task_started", id: `old-task-${Math.floor(i / 20)}`, description: `Earlier task ${Math.floor(i / 20)}`, agent_type: "Explore", background: true }
      : i % 20 === 19 ? { type: "task_finished", id: `old-task-${Math.floor(i / 20)}`, status: "completed", summary: "Done" }
      : { type: "task_step", task_id: `old-task-${Math.floor(i / 20)}`, id: `step-${i}`, tool: "Read", text: `file-${i}`, ok: true },
  }));
  const lastTask = (length: number) => {
    const inc = incremental.mock.calls.map(call => call[1].length).lastIndexOf(length);
    if (inc >= 0) return incremental.mock.results[inc]!.value.blocks.find((b: grouping.Block) => b.kind === "task" && b.id === "old-task-0");
    const full = whole.mock.calls.map(call => call[0].length).lastIndexOf(length);
    return full >= 0 ? whole.mock.results[full]!.value.find((b: grouping.Block) => b.kind === "task" && b.id === "old-task-0") : undefined;
  };
  const { lead, api } = await ready({ workers: 0, historyRows: rows });
  await waitFor(() => expect(useTranscript.getState().status[lead.id]?.kind).toBe("loaded"));
  await waitFor(() => expect(lastTask(1000)).toBeDefined());
  const earlier = lastTask(1000);
  act(() => api.emit("transcript-appended", { session_id: lead.id, item: {
    seq: 1001, at: "2026-11-19T10:01:00Z", event: { type: "notice", text: "Only this row is new" },
  } }));
  await waitFor(() => expect(lastTask(1001)).toBeDefined());
  expect(lastTask(1001)).toBe(earlier);
});

// S-TEAM-3
test("running_subagent_keeps_its_start_and_steps_outside_the_latest_page", async () => {
  const { lead, user } = await ready({ oldRunningTask: true });
  const tile = await within(strip()).findByRole("button", { name: /Explore/ });
  expect(tile).toHaveTextContent("Inspect all files");
  await user.click(tile);
  expect(within(document.querySelector<HTMLElement>(".team-stage")!).getByText("file0.ts")).toBeVisible();
  expect(useTranscript.getState().bySession[lead.id]?.[0]?.seq).toBeGreaterThan(1);
});

test("esc_closes_details_overlay_before_going_back", async () => {
  const original = window.matchMedia;
  vi.spyOn(window, "matchMedia").mockImplementation(query =>
    query === "(max-width: 1099px)" ? { ...original(query), matches: true } : original(query));
  const { api, lead } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  act(() => useUi.getState().setDetailsOpen(true));
  expect(document.getElementById("session-details")).toBeInTheDocument();
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().detailsOpen).toBe(false);
  expect(document.getElementById("session-details")).not.toBeInTheDocument();
  expect(useUi.getState().currentSessionId).toBe("worker0");
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stop).not.toHaveBeenCalled();
});

test("esc_clears_sidebar_selection_before_going_back", async () => {
  const { api, lead } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  act(() => {
    useUi.getState().toggleSelected("worker0");
    useUi.getState().toggleSelected("worker1");
  });
  expect(useUi.getState().selectedSessions.size).toBe(2);
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().selectedSessions.size).toBe(0);
  expect(useUi.getState().currentSessionId).toBe("worker0");
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stop).not.toHaveBeenCalled();
});

test("esc_goes_back_after_viewer_reopens_composer", async () => {
  const { api, lead } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  const original = document.querySelector(".team-stage .composer");
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: "worker0", path: "README.md" }));
  expect(document.querySelector(".team-stage .composer")).toBeNull();
  act(() => useUi.getState().closeViewer());
  expect(document.querySelector(".team-stage .composer")).not.toBe(original);
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stop).not.toHaveBeenCalled();
});

test("esc_inside_empty_running_worker_composer_still_stops", async () => {
  const { api } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  // T17-13: the selected worker has its own private composer label.
  const box = screen.getByRole("textbox", { name: "Nhắn riêng cho Worker 1…" });
  box.focus();
  fireEvent.keyDown(box, { key: "Escape" });
  expect(stop).toHaveBeenCalledWith("worker0");
  expect(useUi.getState().currentSessionId).toBe("worker0");
});

test("subagent_selection_resets_on_session_change", async () => {
  const { user, lead } = await ready();
  await user.click(await within(strip()).findByRole("button", { name: /Explore/ }));
  expect(document.querySelector(".team-stage .composer")).toBeNull();
  act(() => useUi.getState().openSession("worker0"));
  act(() => useUi.getState().openSession(lead.id));
  expect(document.querySelector(".team-stage .composer")).not.toBeNull();
  expect(document.querySelector(".team-stage .subnote")).toBeNull();
});

test("worker_open_hydrates_lead_even_with_a_live_item", async () => {
  const { api, lead } = await ready({ onWorker: true, liveLead: true });
  expect(await within(strip()).findByRole("button", { name: /Explore/ })).toBeInTheDocument();
  expect(useTranscript.getState().bySession[lead.id]?.some(item => item.seq === 8)).toBe(true);
  expect(api.calls.filter(c => c.name === "sessionOpen" && c.args[0] === lead.id)).toHaveLength(1);
});

test("picking_subagent_from_worker_opens_lead_and_keeps_subagent_selected", async () => {
  const { user, lead } = await ready({ onWorker: true });
  await user.click(await within(strip()).findByRole("button", { name: /Explore/ }));
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(document.querySelector(".team-stage .subnote")).not.toBeNull();
  expect(document.querySelector(".team-stage .composer")).toBeNull();
  await user.click(within(strip()).getByRole("button", { name: /Phiên chính/ }));
  expect(document.querySelector(".team-stage .composer")).not.toBeNull();
});

test("tile_status_is_inside_header_and_worker_label_is_distinct_from_title", async () => {
  const { user } = await ready();
  const tile = within(strip()).getByRole("button", { name: /Worker 0/ });
  expect(tile.querySelector(".team-tile-head .team-status")).not.toBeNull();
  expect(tile.querySelector("strong")).toHaveTextContent("Worker 1");
  expect(tile.querySelector(".team-tile-name > span")).toHaveTextContent("Worker 0");
  await user.click(tile);
  expect(useUi.getState().currentSessionId).toBe("worker0");
});

// S-TEAM-3
test("click_tile_brings_it_up_and_back", async () => {
  const { user, lead } = await ready();
  await user.click(await within(strip()).findByRole("button", { name: /Worker 0/ }));
  expect(useUi.getState().currentSessionId).toBe("worker0");
  expect(document.querySelector(".team-stage .chat")).toHaveAttribute("aria-label", "Worker 0");
  await user.click(screen.getByRole("button", { name: "Về phiên chính" }));
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  await user.click(await within(strip()).findByRole("button", { name: /Explore/ }));
  const stage = document.querySelector<HTMLElement>(".team-stage")!;
  expect(within(stage).getByText("Sub-agent chạy bên trong phiên chính: chỉ xem, không nhắn riêng được.")).toBeInTheDocument();
  expect(stage.querySelector(".composer")).toBeNull();
  for (let i = 0; i < 5; i++) expect(within(stage).getByText(`file${i}.ts`)).toBeInTheDocument();
  expect(within(stage).getByText("All inspected")).toBeInTheDocument();
  await user.click(within(strip()).getByRole("button", { name: /Phiên chính/ }));
  expect(document.querySelector(".team-stage .composer")).not.toBeNull();
});

test("keys_1_to_9_and_esc", async () => {
  const { lead } = await ready({ workers: 9, tasks: false });
  for (let n = 1; n <= 9; n++) {
    // G01: actions are siblings of the member select button and do not get number shortcuts.
    const target = strip().querySelectorAll("[data-member-key]")[n - 1]!.getAttribute("data-member-key");
    fireEvent.keyDown(document.body, { key: String(n) });
    expect(useUi.getState().currentSessionId).toBe(target);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(useUi.getState().currentSessionId).toBe(lead.id);
  }
  const box = screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" });
  fireEvent.keyDown(box, { key: "1" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  act(() => useUi.getState().setPaletteOpen(true));
  fireEvent.keyDown(document.body, { key: "1" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
});

test("needs_you_tile_comes_first", async () => {
  await ready();
  // G01: only member select buttons participate in tile ordering.
  expect(strip().querySelectorAll("[data-member-key]")[0]).toHaveAccessibleName(/Worker 1/);
});

// S-TEAM-3
test("short_window_uses_chip_strip", async () => {
  const original = window.matchMedia;
  let short = true;
  const media = Object.assign(new EventTarget(), {
    matches: short, media: "(max-height: 799px)", onchange: null,
    addListener: () => {}, removeListener: () => {},
  });
  vi.spyOn(window, "matchMedia").mockImplementation(query => query === media.media ? media : original(query));
  await ready();
  expect(strip()).toHaveClass("team-strip-chips");
  expect(within(strip()).getAllByRole("button")[0]).toHaveAccessibleName(/Worker 1/);
  act(() => { short = false; media.matches = short; media.dispatchEvent(new Event("change")); });
  expect(strip()).not.toHaveClass("team-strip-chips");
});

// S-TEAM-13
test("no_strip_without_team", async () => {
  const { api } = await ready({ team: false, workers: 0, tasks: false });
  expect(strip()).toBeNull();
  expect(document.querySelector(".meeting-view")).toBeNull();
  expect(document.querySelector(".main > .chat")).not.toBeNull();
  expect(api.calls.filter(c => c.name === "sessionPeek")).toEqual([]);
});

test("empty_strip_text", async () => {
  await ready({ workers: 0, tasks: false });
  expect(await screen.findByText("Chưa có worker. Phiên chính sẽ tạo worker và sub-agent khi chia việc.")).toBeInTheDocument();
});

test("orphan_worker_keeps_plain_chat", async () => {
  await ready({ workers: 0, tasks: false });
  act(() => {
    const lead = useSessions.getState().byId["s-wait"]!;
    useSessions.getState().upsert({ ...lead, team: { role: "worker", lead_id: "missing" } });
  });
  expect(document.querySelector(".meeting-view")).toBeNull();
  expect(document.querySelector(".main > .chat")).not.toBeNull();
});
