import { act, fireEvent, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Profiler } from "react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Transcript } from "../../next/Transcript";
import { MessageBubble } from "./MessageBubble";

const markdown = vi.hoisted(() => ({ renders: 0, texts: [] as string[] }));
vi.mock("react-markdown", async importOriginal => {
  const mod = await importOriginal<typeof import("react-markdown")>();
  return { ...mod, default: (props: Parameters<typeof mod.default>[0]) => {
    markdown.renders++;
    markdown.texts.push(String(props.children));
    return <mod.default {...props} />;
  } };
});

// S-RS-14: reloading history regroups rows without changing their sealed markdown.
test("regrouping_does_not_reparse_unchanged_sealed_messages", () => {
  const item = { seq: 1, at: "t", event: { type: "assistant_text", id: "sealed", text: "A **finished** answer" } } as const;
  renderWithApi(<Transcript sessionId="s-run" />);
  act(() => useTranscript.getState().load("s-run", [item]));
  const row = screen.getByText("finished").closest(".tr-row");
  markdown.renders = 0;
  act(() => useTranscript.getState().load("s-run", [{ ...item, event: { ...item.event } }]));
  expect(row, "regroup keeps the sealed message mounted").toBeInTheDocument();
  expect(markdown.renders, "unchanged sealed text after a full regroup").toBe(0);

  act(() => useTranscript.getState().load("s-run", [{ ...item, event: { ...item.event, text: "An **updated** answer" } }]));
  expect(markdown.renders, "changed sealed text must be parsed").toBe(1);
  expect(screen.getByText("updated")).toBeVisible();
});

// S-RS-14, S-IMG-2: a cached parse must still follow the session's components.
test("sealed_markdown_reparses_when_session_context_changes", () => {
  const props = { side: "other", text: "A **finished** answer", first: true, last: true } as const;
  const { rerender } = renderWithApi(<MessageBubble {...props} sessionId="s-run" />);
  markdown.renders = 0;
  rerender(<MessageBubble {...props} sessionId="s-other" />);
  expect(markdown.renders, "session-bound renderers must refresh").toBe(1);
  expect(screen.getByText("finished")).toBeVisible();
});

// S-RS-14: 20 KB over 20 frames; a finished paragraph must never be parsed again.
test("streaming_reparses_only_the_last_block", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = [];
  const durations: number[] = [];
  renderWithApi(<Profiler id="stream20k" onRender={(_id, _phase, duration) => durations.push(duration)}><Transcript sessionId="s-run" /></Profiler>, api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  vi.useFakeTimers();
  const off = wireStores(api);
  const paragraphs = Array.from({ length: 10 }, (_, i) => (`Paragraph ${i}: ` + "**bold** and words ".repeat(120)).slice(0, 2046));
  const frameParses: number[] = [];
  markdown.texts = [];
  durations.length = 0;
  try {
    for (const paragraph of paragraphs) {
      const middle = Math.floor(paragraph.length / 2);
      for (const delta of [paragraph.slice(0, middle), paragraph.slice(middle) + "\n\n"]) {
        const before = markdown.renders;
        act(() => api.emit("assistant-delta", { session_id: "s-run", id: "stream20k", delta }));
        act(() => vi.advanceTimersToNextFrame());
        frameParses.push(markdown.renders - before);
      }
    }
    console.info("M21-T07a profiler", JSON.stringify({ bytes: paragraphs.join("\n\n").length + 2, frames: 20,
      commits: durations.length, total_ms: durations.reduce((a, b) => a + b, 0), max_ms: Math.max(...durations), durations_ms: durations }));
    expect(frameParses).toEqual(Array(20).fill(1));
    for (const paragraph of paragraphs) expect(markdown.texts.filter(text => text.includes(paragraph)), paragraph.slice(0, 20)).toHaveLength(1);
  } finally { off(); vi.useRealTimers(); }
});

// S-GL-14
test("delta_burst_renders_once_per_frame", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = Array.from({ length: 5000 }, (_, i) => ({
    seq: i + 1, at: "t", event: { type: "notice", text: `Message ${i + 1}` },
  }));
  const onRender = vi.fn();
  renderWithApi(<Profiler id="transcript" onRender={onRender}><Transcript sessionId="s-run" /></Profiler>, api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  expect(screen.getByText("Message 5000")).toBeInTheDocument();
  expect(useTranscript.getState().bySession["s-run"]).toHaveLength(200);
  vi.useFakeTimers();
  const off = wireStores(api);
  try {
    markdown.renders = 0;
    onRender.mockClear();
    for (let i = 0; i < 100; i++) {
      act(() => api.emit("assistant-delta", { session_id: "s-run", id: "draft", delta: "a" }));
    }
    expect(markdown.renders, "renders before the frame").toBe(0);
    act(() => vi.advanceTimersToNextFrame());
    expect(markdown.renders, "renders within the frame").toBe(1);
    expect(onRender).toHaveBeenCalledTimes(1);
    expect(screen.getByText("a".repeat(100))).toBeInTheDocument();
  } finally {
    off();
    vi.useRealTimers();
  }
});

// S-CH-17
test("prepending_a_core_page_keeps_scroll_and_read_order", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.sessions.find(session => session.id === "s-run")!.last_seen_seq = 240;
  api.seed.transcripts["s-run"] = Array.from({ length: 250 }, (_, i) => ({
    seq: i + 1, at: "t", event: { type: "notice", text: `Message ${i + 1}` },
  }));
  renderWithApi(<Transcript sessionId="s-run" />, api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  const list = screen.getByRole("log");
  Object.defineProperties(list, {
    clientHeight: { value: 100 },
    scrollHeight: { get: () => list.querySelectorAll(".tr-sys").length * 10 },
  });
  list.scrollTop = 100;
  fireEvent.scroll(list);
  const earlier = await screen.findByRole("button", { name: "Show earlier messages" });
  earlier.focus();
  await act(async () => { fireEvent.click(earlier); });
  expect(list.scrollTop).toBe(600);
  expect(list).toHaveFocus();
  expect(Array.from(list.querySelectorAll(".tr-sys")).map(row => row.textContent))
    .toEqual(api.seed.transcripts["s-run"].map(row => row.event.type === "notice" && row.event.text));
  const divider = screen.getByRole("separator");
  expect(divider.previousElementSibling).toHaveTextContent("Message 240");
  expect(divider.nextElementSibling).toHaveTextContent("Message 241");
});

// S-CH-17
test("pending_cards_older_than_the_render_window_stay_reachable", async () => {
  const api = new FakeApi();
  const id = "s-run";
  const rows = Array.from({ length: 250 }, (_, index): import("../../bindings/TranscriptItem").TranscriptItem => ({
    seq: index + 1, at: "t", event: { type: "notice", text: `Message ${index + 1}` },
  }));
  const deadline = new Date(Date.now() + 60_000).toISOString();
  rows[10]!.event = { type: "permission_requested", request_id: "permission", tool: "Read", input: null, reason: null, deadline };
  rows[11]!.event = { type: "question_asked", request_id: "question", questions: [], deadline };
  api.seed.transcripts[id] = rows;
  renderWithApi(<Transcript sessionId={id} />, api);
  await act(() => useTranscript.getState().fetch(api, id));
  expect(screen.getByRole("log").querySelector('[data-request-id="permission"]')).toBeInTheDocument();
  expect(screen.getByRole("log").querySelector('[data-request-id="question"]')).toBeInTheDocument();
  expect(screen.queryByText("Message 1")).toBeNull();
});

const history = (length: number) => Array.from({ length }, (_, i) => ({
  seq: i + 1, at: "t", event: { type: "notice", text: `Message ${i + 1}` } as const,
}));

// S-CH-17
test("open_loads_one_page_then_earlier_from_core", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = history(250);
  const read = vi.spyOn(api, "sessionTranscriptPage");
  renderWithApi(<Transcript sessionId="s-run" />, api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  expect(read, "opening the transcript must not read the older page").not.toHaveBeenCalled();
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Show earlier messages" })); });
  expect(read).toHaveBeenCalledExactlyOnceWith("s-run", 51);
  expect(screen.getByText("Message 1")).toBeVisible();
});

// S-CH-17
test("prepending_a_task_start_keeps_the_merged_card_anchored_and_focused", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const rows: import("../../bindings/TranscriptItem").TranscriptItem[] = history(202);
  rows[1]!.event = { type: "task_started", id: "task", description: "Inspect files", agent_type: "Explore", background: true };
  rows[2]!.event = { type: "task_step", task_id: "task", id: "read", tool: "Read", text: "example.txt", ok: true };
  api.seed.transcripts["s-run"] = rows;
  const rect = (top: number, height: number) => ({ top, height, bottom: top + height }) as DOMRect;
  const measure = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");
  let resized!: () => void;
  let extra = 0;
  const original = globalThis.ResizeObserver;
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: () => void) { resized = callback; }
    observe() {}
    disconnect() {}
  });
  try {
    renderWithApi(<Transcript sessionId="s-run" />, api);
    await act(() => useTranscript.getState().fetch(api, "s-run"));
    const list = screen.getByRole("log");
    measure.mockImplementation(function (this: HTMLElement) {
      if (this === list) return rect(0, 100);
      if (this.querySelector(".task-card")) {
        const older = list.querySelectorAll("[data-transcript-row]").length - 200;
        return rect(10 + older * 10 + extra - list.scrollTop, 20);
      }
      return rect(-20, 10);
    });
    const card = screen.getByText("example.txt").closest("[data-transcript-row]");
    const earlier = screen.getByRole("button", { name: "Show earlier messages" });
    earlier.focus();
    await act(async () => { fireEvent.click(earlier); });
    expect(screen.getByText("Inspect files")).toBeVisible();
    expect(card, "the same card should keep its row when the older start arrives").toBeInTheDocument();
    expect(card).toHaveFocus();
    expect(list.querySelectorAll("[data-transcript-row]"), "the older notice adds one row and the start merges").toHaveLength(201);
    expect(list.scrollTop).toBe(10);
    extra = 30;
    act(() => resized());
    expect(list.scrollTop, "keep the merged card anchored through a late resize").toBe(40);
  } finally {
    measure.mockRestore();
    vi.stubGlobal("ResizeObserver", original);
  }
});

// S-CH-17
test("keyboard_retry_keeps_focus_when_the_page_fails_again", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = history(250);
  let reject!: (error: Error) => void;
  vi.spyOn(api, "sessionTranscriptPage")
    .mockRejectedValueOnce(new Error("initial failure"))
    .mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  renderWithApi(<Transcript sessionId="s-run" />, api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Show earlier messages" })); });
  const retry = screen.getByRole("button", { name: "Try again" });
  retry.focus();
  await userEvent.setup().keyboard("{Enter}");
  await act(async () => reject(new Error("retry failure")));
  expect(screen.getByRole("button", { name: "Try again" }), "keyboard focus after a failed retry").toHaveFocus();
});

// S-CH-17
test("earlier_load_shows_progress_and_retries_the_same_cursor_after_failure", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = history(250);
  const page = api.sessionTranscriptPage.bind(api);
  let reject!: (error: Error) => void;
  const read = vi.spyOn(api, "sessionTranscriptPage").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  renderWithApi(<Transcript sessionId="s-run" />, api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Show earlier messages" })); });
  expect(screen.getByText("Loading earlier messages…")).toBeVisible();
  await act(async () => reject(new Error("history unavailable")));
  expect(screen.getByText("Couldn't load earlier messages")).toBeVisible();
  read.mockImplementation(page);
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Try again" })); });
  expect(read.mock.calls.map(call => call.slice(0, 2))).toEqual([["s-run", 51], ["s-run", 51]]);
  expect(screen.getByText("Message 1")).toBeVisible();
});

// S-CH-17
test("middle_page_keeps_a_visible_row_focused_and_anchored_through_resize_until_scroll", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = history(450);
  let resized!: () => void;
  const original = globalThis.ResizeObserver;
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: () => void) { resized = callback; }
    observe() {}
    disconnect() {}
  });
  const rect = (top: number, height: number) => ({ top, height, bottom: top + height }) as DOMRect;
  const measure = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");
  let extra = 0;
  try {
    renderWithApi(<Transcript sessionId="s-run" />, api);
    await act(() => useTranscript.getState().fetch(api, "s-run"));
    const list = screen.getByRole("log");
    Object.defineProperties(list, {
      clientHeight: { value: 100 },
      scrollHeight: { get: () => list.querySelectorAll(".tr-sys").length * 10 + extra },
    });
    measure.mockImplementation(function (this: HTMLElement) {
      if (this === list) return rect(0, 100);
      if (this.matches(".tr-earlier")) return rect(-list.scrollTop, 10);
      const matches = Array.from(list.querySelectorAll(".tr-sys"));
      const row = this.matches(".tr-sys") ? this : this.querySelector(".tr-sys");
      return row ? rect((matches.indexOf(row) + 1) * 10 + extra - list.scrollTop, 10) : rect(0, 0);
    });
    list.scrollTop = 100;
    fireEvent.scroll(list);
    const earlier = await screen.findByRole("button", { name: "Show earlier messages" });
    earlier.focus();
    await act(async () => { fireEvent.click(earlier); });
    expect(list.scrollTop).toBe(2100);
    expect(document.activeElement, "focus moves to the first visible row").toHaveTextContent("Message 260");
    expect(earlier).toBeInTheDocument();
    extra = 30;
    act(() => resized());
    expect(list.scrollTop, "late height change before anchor is compensated").toBe(2130);
    list.scrollTop = 2140;
    fireEvent.scroll(list);
    extra = 50;
    act(() => resized());
    expect(list.scrollTop, "reader scroll releases the anchor").toBe(2140);
    const lastPage = await screen.findByRole("button", { name: "Show earlier messages" });
    const visibleRow = Array.from(list.querySelectorAll<HTMLElement>("[data-transcript-row]"))
      .find(row => row.getBoundingClientRect().bottom > 0);
    expect(visibleRow).toBeDefined();
    lastPage.focus();
    await act(async () => { fireEvent.click(lastPage); });
    expect(lastPage).not.toBeInTheDocument();
    expect(visibleRow).toHaveFocus();
  } finally {
    measure.mockRestore();
    vi.stubGlobal("ResizeObserver", original);
  }
});

// S-CH-17
test("opening_an_evicted_empty_conversation_shows_loading_until_the_snapshot", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const id = "s-run";
  api.seed.transcripts[id] = [];
  const { rerender } = renderWithApi(<Transcript sessionId={id} />, api);
  const store = useTranscript.getState;
  await act(() => store().fetch(api, id));
  rerender(<></>);
  await act(async () => {
    for (const { id: other } of api.seed.sessions.filter(s => s.id !== id).slice(0, 4)) await store().fetch(api, other);
  });
  expect(store().bySession[id]).toBeUndefined();
  rerender(<Transcript sessionId={id} />);
  let resolve!: (page: Awaited<ReturnType<FakeApi["sessionOpen"]>>) => void;
  vi.spyOn(api, "sessionOpen").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  let opening!: Promise<void>;
  await act(async () => { opening = store().fetch(api, id); });
  expect(screen.getByText("Loading conversation…")).toBeVisible();
  expect(screen.queryByText("No messages yet")).toBeNull();
  await act(async () => { resolve({ items: [], has_more: false }); await opening; });
  expect(screen.getByText("No messages yet")).toBeVisible();
});
