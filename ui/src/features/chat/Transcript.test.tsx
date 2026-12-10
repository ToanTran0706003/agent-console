import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { withDeadlines } from "../../ipc/deadline";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Transcript } from "./Transcript";

let off: (() => void) | undefined;
beforeEach(() => setLanguage("en"));
afterEach(() => {
  off?.();
  off = undefined;
  vi.useRealTimers();
});

// S-RS-12, S-GL-8
test("open_that_never_answers_offers_retry", async () => {
  vi.useFakeTimers();
  const target = new FakeApi();
  const open = vi.spyOn(target, "sessionOpen").mockImplementation(() => new Promise(() => {}));
  const api = withDeadlines(target);
  renderWithApi(<Transcript sessionId="s-run" />, api);
  await act(async () => { void useTranscript.getState().fetch(api, "s-run").catch(() => {}); });
  expect(screen.getByText("Loading conversation…")).toBeInTheDocument();
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  const retry = screen.queryByRole("button", { name: "Try again" });
  expect(retry).not.toBeNull();
  expect(retry).toHaveFocus();
  await act(async () => { fireEvent.click(retry!); });
  expect(open).toHaveBeenCalledTimes(2);
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
});

// S-RS-12, S-GL-8
test.each(["list", "composer"])("open_timeout_focus_guard: %s", async origin => {
  vi.useFakeTimers();
  const target = new FakeApi();
  vi.spyOn(target, "sessionOpen").mockImplementation(() => new Promise(() => {}));
  const api = withDeadlines(target);
  renderWithApi(<><Transcript sessionId="s-run" /><textarea aria-label="composer" /></>, api);
  await act(async () => { void useTranscript.getState().fetch(api, "s-run").catch(() => {}); });
  const composer = screen.getByRole("textbox", { name: "composer" });
  (origin === "list" ? screen.getByTestId("transcript-list") : composer).focus();
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  expect(origin === "list" ? screen.getByRole("button", { name: "Try again" }) : composer).toHaveFocus();
});

let seq = 1000;
const item = (event: AgentEvent): TranscriptItem => ({ seq: ++seq, at: "2026-11-17T09:00:00Z", event });
const textItem = (id: string, text: string) => item({ type: "assistant_text", id, text });
const userItem = (text: string, attachments: string[] = []) => item({ type: "user_message", text, attachments, steered: false });

/** The transcript of `sessionId` with `items` already in the store, on a fake that is wired to the stores. */
function show(items: TranscriptItem[], sessionId = "s-run") {
  const api = new FakeApi();
  const view = renderWithApi(<Transcript sessionId={sessionId} />, api);
  off = wireStores(api);
  act(() => useTranscript.getState().load(sessionId, items));
  return view;
}

/** jsdom has no layout: give the list the geometry of a scrolled 2000 px transcript in a 500 px window. */
function geometry(list: HTMLElement, scrollHeight = 2000) {
  const size = { scrollHeight, clientHeight: 500 };
  Object.defineProperty(list, "scrollHeight", { configurable: true, get: () => size.scrollHeight });
  Object.defineProperty(list, "clientHeight", { configurable: true, get: () => size.clientHeight });
  return size;
}

// S-RS-16: the view trims only when following; scrolling up preserves the loaded rows.
test("following_reader_is_trimmed_reader_scrolled_up_is_not", () => {
  show([]);
  const list = screen.getByTestId("transcript-list");
  geometry(list);
  list.scrollTop = 1500;
  fireEvent.scroll(list);
  const rows = Array.from({ length: 2300 }, (_, i): TranscriptItem => ({ seq: i + 1, at: "t", event: { type: "notice", text: `row ${i + 1}` } }));
  act(() => useTranscript.getState().load("s-run", rows));
  expect(useTranscript.getState().bySession["s-run"]).toHaveLength(2000);
  expect(useTranscript.getState().bySession["s-run"]?.[0]?.seq).toBe(301);
  list.scrollTop = 0;
  fireEvent.scroll(list);
  act(() => {
    for (let seq = 2301; seq <= 2601; seq++) useTranscript.getState().append("s-run", { seq, at: "t", event: { type: "notice", text: `row ${seq}` } });
  });
  expect(useTranscript.getState().bySession["s-run"]).toHaveLength(2301);
  expect(useTranscript.getState().bySession["s-run"]?.[0]?.seq).toBe(301);
  expect(list.scrollTop).toBe(0);
});

// S-RS-16: asking for earlier rows keeps that history even after returning to the end.
test("a_reader_who_asked_for_earlier_rows_is_not_trimmed", () => {
  show(Array.from({ length: 2200 }, (_, i): TranscriptItem => ({ seq: i + 1, at: "t", event: { type: "notice", text: `row ${i + 1}` } })));
  const list = screen.getByTestId("transcript-list");
  geometry(list);
  fireEvent.click(screen.getByRole("button", { name: /^Show \d+ earlier messages$/ }));
  list.scrollTop = 1500;
  fireEvent.scroll(list);
  act(() => {
    for (let seq = 2201; seq <= 2301; seq++) useTranscript.getState().append("s-run", { seq, at: "t", event: { type: "notice", text: `row ${seq}` } });
  });
  expect(useTranscript.getState().bySession["s-run"]).toHaveLength(2301);
  expect(useTranscript.getState().bySession["s-run"]?.[0]?.seq).toBe(1);
});

// S-CH-2
test("renders markdown, notice keys and streaming draft", async () => {
  const api = new FakeApi();
  renderWithApi(<Transcript sessionId="s-run" />, api);
  off = wireStores(api);
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  expect(await screen.findByRole("code")).toBeInTheDocument(); // the seed has one fenced block
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: item({ type: "notice", text: "notice.steered" }) }));
  expect(screen.getByText("Steered into the running turn")).toBeInTheDocument();
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "msg_D", delta: "Hel" }));
  expect((await screen.findByText("Hel")).closest('[aria-busy="true"]')).not.toBeNull();
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "msg_D", delta: "lo" }));
  expect((await screen.findByText("Hello")).closest('[aria-busy="true"]')).not.toBeNull();
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: textItem("msg_D:0", "Hello, done") }));
  expect(screen.queryByText("Hello")).toBeNull();
  expect(screen.getByText("Hello, done")).toBeInTheDocument();
  expect(document.querySelector('[aria-busy="true"]')).toBeNull();
});

// S-CH-2
test("a Codex draft is replaced by a final text that has the same id", async () => {
  const { api } = show([userItem("hi")]);
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "item_1", delta: "Working on" }));
  expect(await screen.findByText("Working on")).toBeInTheDocument();
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: textItem("item_1", "Working on it") }));
  expect(screen.queryByText("Working on")).toBeNull();
  expect(screen.getByText("Working on it")).toBeInTheDocument();
});

test("a draft shows even before the session has any item, and is not the empty state", async () => {
  const { api } = show([]);
  expect(screen.getByText("No messages yet")).toBeInTheDocument();
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "m", delta: "first words" }));
  expect(await screen.findByText("first words")).toBeInTheDocument();
  expect(screen.queryByText("No messages yet")).toBeNull();
});

// S-CH-17
test("a_mounted_live_region_announces_a_draft_until_it_ends", async () => {
  const { api } = show([]);
  const status = screen.getByRole("status");
  expect(status).toBeEmptyDOMElement();
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "m", delta: "First" }));
  expect((await screen.findByText("Agent is writing")).parentElement).toBe(status);
  expect(status.closest("[aria-busy]")).toBeNull();
  const text = status.firstChild;
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "m", delta: " chunk" }));
  expect(await screen.findByText("First chunk")).toBeInTheDocument();
  expect(status.firstChild).toBe(text);
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: textItem("m", "Done") }));
  expect(status).toBeEmptyDOMElement();
});

// S-CH-2
test("user bubbles sit right, agent bubbles left, with the attachments of the message", async () => {
  show([userItem("Fix the total", ["C:\\work\\notes\\plan.md", "/home/me/shot.png"]), textItem("m:0", "On it.")]);
  const mine = screen.getByText("Fix the total").closest(".tr-row");
  expect(mine).toHaveClass("mine");
  expect(within(mine as HTMLElement).getByText("plan.md")).toBeInTheDocument();
  // S-IMG-2: a name like a picture holds a tile box until the core answers; a refused one becomes the chip.
  expect(await within(mine as HTMLElement).findByText("shot.png")).toBeInTheDocument();
  expect(screen.getByText("On it.").closest(".tr-row")).toHaveClass("other");
});

test("consecutive messages preserve first and last grouping classes", () => {
  show([textItem("a:0", "one"), textItem("a:1", "two"), textItem("a:2", "three")]);
  const bubbles = ["one", "two", "three"].map(t => screen.getByText(t).closest(".bub")!);
  expect(bubbles.map(b => [b.classList.contains("f"), b.classList.contains("l")])).toEqual([
    [true, false],
    [false, false],
    [false, true],
  ]);
});

// S-CH-2 (M28-T03)
test("each tool call is its own row that opens to what it did, and closes again", async () => {
  const { user } = show([
    item({ type: "tool_started", id: "t1", name: "Bash", input: { command: "git status\n--short" } }),
    item({ type: "tool_finished", id: "t1", ok: true, output_preview: "clean" }),
    item({ type: "tool_started", id: "t2", name: "Write", input: { file_path: "C:\\work\\a.txt", content: "hi" } }),
    item({ type: "tool_finished", id: "t2", ok: false, output_preview: "denied by policy\nsecond line" }),
    item({ type: "tool_started", id: "t3", name: "Read", input: { file_path: "C:\\work\\b.txt" } }),
  ]);
  const rows = screen.getAllByRole("listitem");
  expect(rows).toHaveLength(3);
  const bash = screen.getByRole("button", { name: /^Run git status/ });
  expect(bash).toHaveAttribute("aria-expanded", "false");
  expect(bash).not.toHaveTextContent("--short"); // the first line of the command only
  // a failed call starts open on the whole of its error
  expect(screen.getByRole("button", { name: /^Write a\.txt C:\\work/ })).toHaveAttribute("aria-expanded", "true");
  expect(rows[1]!.querySelector(".tg-out")?.textContent).toBe("denied by policy\nsecond line");
  expect(within(rows[2]!).getByRole("img", { name: "Working" })).toBeInTheDocument(); // started, not finished: still running
  await user.click(bash);
  expect(bash).toHaveAttribute("aria-expanded", "true");
  expect(rows[0]!.querySelector(".tg-cmd")?.textContent).toBe("$ git status\n--short");
  expect(rows[0]!.querySelector(".tg-out")?.textContent).toBe("clean");
  await user.click(bash);
  expect(bash).toHaveAttribute("aria-expanded", "false");
  expect(rows[0]!.querySelector(".tg-detail")).toBeNull();
});

// S-CH-2 (M28-T03)
test("a file change no call reported is a row with its change word, and opens to its diff", async () => {
  const diff = "@@ -1 +1 @@\n-old line\n+new line";
  const { user } = show([item({ type: "file_changed", id: "f1", path: "lib/total.dart", kind: "update", diff })]);
  await user.click(screen.getByRole("button", { name: /^Edit total\.dart lib/ }));
  const row = screen.getByRole("listitem");
  expect(row).not.toHaveTextContent("update");
  const pre = row.querySelector("pre")!;
  expect(pre.textContent).toBe(diff);
  expect(pre.querySelector(".add")).toHaveTextContent("+new line");
  expect(pre.querySelector(".del")).toHaveTextContent("-old line");
});

// S-CH-2 (M28-T03)
test("thinking with a summary is a button that opens it; thinking without one shows nothing", async () => {
  const { user } = show([item({ type: "thinking", id: "m:0", summary: "Weighing two indexes" }), item({ type: "thinking", id: "n:0", summary: null })]);
  expect(screen.getAllByText("Thought")).toHaveLength(1);
  const button = screen.getByRole("button", { name: "Thought" });
  expect(button).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByText("Weighing two indexes")).toBeNull();
  await user.click(button);
  expect(screen.getByText("Weighing two indexes")).toBeInTheDocument();
});

test("notices are grey centred lines, an exit says so, an error is red and its key is translated", () => {
  show([
    item({ type: "notice", text: "notice.stopped" }),
    item({ type: "notice", text: "Renamed branch a → b" }),
    item({ type: "exited", code: 3 }),
    item({ type: "exited", code: null }),
    item({ type: "error", message: "notice.cli_missing" }),
    item({ type: "error", message: "boom" }),
  ]);
  expect(screen.getByText("Stopped the running turn").closest(".tr-sys")).not.toHaveClass("err");
  expect(screen.getByText("Renamed branch a → b")).toBeInTheDocument();
  expect(screen.getByText("Process exited (code 3)")).toBeInTheDocument();
  expect(screen.getByText("Process exited")).toBeInTheDocument();
  expect(screen.getByText("Agent CLI not found. Install it, or choose its path in Settings > Agents.").closest(".tr-sys")).toHaveClass("err");
  expect(screen.getByText("boom").closest(".tr-sys")).toHaveClass("err");
});

test("the language of a notice follows the interface language", () => {
  show([item({ type: "notice", text: "notice.steered" })]);
  expect(screen.getByText("Steered into the running turn")).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(screen.getByText("Chen vào lượt đang chạy, không ngắt agent")).toBeInTheDocument();
});

// S-SW-11, S-CH-20: a turn the usage limit stopped is a red line that names the window (or the model) and when it comes
// back, with the CLI's own words under it.
test("a_limit_row_names_the_window_and_the_reset", () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 10, 12, 0, 0));
  const words = "You've hit your 5-hour limit · resets 2:30pm";
  show([
    item({ type: "limit_reached", window: "five_hour", model: null, resets_at: new Date(2026, 11, 10, 14, 30, 0).toISOString(), message: words }),
    item({ type: "limit_reached", window: "seven_day_opus", model: "opus", resets_at: new Date(2026, 11, 10, 9, 0, 0).toISOString() }),
    item({ type: "limit_reached", window: "overage", model: null, resets_at: null }),
    item({ type: "limit_reached", window: null, model: null, resets_at: null }),
  ]);
  const row = screen.getByText("5-hour usage limit reached · back at 14:30").closest(".tr-sys") as HTMLElement;
  expect(row).toHaveClass("err");
  expect(within(row).getByText(words)).toBeInTheDocument();
  expect(screen.getByText("Usage limit reached for opus · it may be available again")).toBeInTheDocument();
  expect(screen.getByText("overage usage limit reached · reset time unknown")).toBeInTheDocument();
  expect(screen.getByText("Usage limit reached · reset time unknown")).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(screen.getByText("Đã hết hạn mức 5 giờ · có lại lúc 14:30")).toBeInTheDocument();
  expect(screen.getByText(words)).toBeInTheDocument();
  expect(screen.getByText("Đã hết hạn mức của opus · có thể đã có lại")).toBeInTheDocument();
  expect(screen.getByText("Đã hết hạn mức · chưa rõ lúc có lại")).toBeInTheDocument();
});

// S-CH-8: an exit with a code other than 0 shows what the agent last printed on stderr: a red line with the CLI's own
// words under it, kept apart from the translated text. Without them it stays the plain line.
test("a_failed_exit_shows_the_agents_last_words", () => {
  const words = "error: unknown option '--bad-flag'\nRun claude --help for usage.";
  show([item({ type: "exited", code: 1, stderr_tail: words }), item({ type: "exited", code: 2 })]);
  const row = screen.getByText("Process exited (code 1)").closest(".tr-sys") as HTMLElement;
  expect(row).toHaveClass("err");
  const detail = row.querySelector(".raw-detail");
  expect(detail?.textContent).toBe(words);
  expect(detail).toHaveAttribute("translate", "no");
  expect(screen.getByText("Process exited (code 2)").closest(".tr-sys")).not.toHaveClass("err");
  act(() => setLanguage("vi"));
  expect(screen.getByText("Tiến trình đã thoát (mã 1)").closest(".tr-sys")).toHaveClass("err");
});

// S-CH-19: a missing conversation is one red row that says what happened and offers "Start a new conversation"; the
// exit of that run is part of it. Once a new conversation started, the old row offers nothing more.
test("a_missing_conversation_row_starts_a_new_one", async () => {
  const items = [
    userItem("hi"),
    item({ type: "conversation_missing", agent_ref: "abc" }),
    item({ type: "exited", code: 1, stderr_tail: "No conversation found with session ID: abc" }),
  ];
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = [...items];
  const start = vi.spyOn(api, "sessionNewConversation");
  const { user } = renderWithApi(<Transcript sessionId="s-run" />, api);
  off = wireStores(api);
  act(() => useTranscript.getState().load("s-run", items));
  const row = screen.getByText("The saved conversation was not found").closest(".tr-sys") as HTMLElement;
  expect(row).toHaveClass("err");
  expect(within(row).getByText(/^The agent cannot continue it\./)).toBeInTheDocument();
  expect(screen.queryByText("Process exited (code 1)")).toBeNull();
  await user.click(within(row).getByRole("button", { name: "Start a new conversation" }));
  expect(start).toHaveBeenCalledWith("s-run");
  expect(await screen.findByText("New conversation started. The agent does not remember the messages above.")).toBeInTheDocument();
  expect(within(row).queryByRole("button")).toBeNull();
  act(() => setLanguage("vi"));
  expect(within(row).getByText("Không tìm thấy cuộc trò chuyện đã lưu")).toBeInTheDocument();
});

test("team app closed notice renders Vietnamese text", () => {
  setLanguage("vi");
  show([item({ type: "notice", text: "notice.team_app_closed" })]);
  expect(screen.getByText("Đã dừng vì ứng dụng tắt")).toBeInTheDocument();
  expect(screen.queryByText("notice.team_app_closed")).toBeNull();
});

test("markdown: a code block has a Copy button that copies its text, a table is a table, a link only copies and never leaves the app", async () => {
  const { user } = show([textItem("m:0", "Run:\n\n```sh\nnpm test\nnpm run build\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nSee [the docs](https://example.com/x?y=1).")]);
  const write = vi.spyOn(navigator.clipboard, "writeText");
  expect(screen.getByRole("code")).toHaveTextContent("npm test");
  await user.click(screen.getByRole("button", { name: "Copy" }));
  expect(write).toHaveBeenCalledWith("npm test\nnpm run build");
  expect(screen.getByRole("table")).toBeInTheDocument();
  const link = screen.getByRole("link", { name: "the docs" });
  expect(fireEvent.click(link)).toBe(false); // default prevented: the window must not navigate
  expect(write).toHaveBeenLastCalledWith("https://example.com/x?y=1");
});

test("markdown: raw HTML and remote images are not rendered", () => {
  show([textItem("m:0", "<script>alert(1)</script><b>raw</b> ![pixel](https://example.com/p.gif)")]);
  expect(document.querySelector("script")).toBeNull();
  expect(document.querySelector("img")).toBeNull();
  expect(screen.getByText(/raw/)).toBeInTheDocument();
});

test("a user message is plain text: markdown marks stay as typed", () => {
  show([userItem("use **bold** and `code`")]);
  expect(screen.getByText("use **bold** and `code`")).toBeInTheDocument();
});

// S-CH-3
test("the transcript follows new items while the reader is at the bottom", () => {
  const { api } = show([userItem("a")]);
  const list = screen.getByTestId("transcript-list");
  const size = geometry(list);
  list.scrollTop = 1500;
  fireEvent.scroll(list);
  size.scrollHeight = 2300;
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: textItem("m:0", "b") }));
  expect(list.scrollTop).toBe(1800);
  expect(screen.queryByRole("button", { name: /new messages?|Jump to latest/ })).toBeNull();
});

// S-CH-3
test("jump to latest appears when scrolled up", async () => {
  const { api, user } = show([userItem("a")]);
  const list = screen.getByTestId("transcript-list");
  geometry(list);
  list.scrollTop = 0;
  fireEvent.scroll(list);
  expect(screen.queryByRole("button", { name: "Jump to latest" })).toBeNull(); // nothing new yet
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: textItem("m:0", "b") }));
  const pill = screen.getByRole("button", { name: "1 new message" });
  expect(list.scrollTop).toBe(0); // the reader is left where they were
  await user.click(pill);
  expect(list.scrollTop).toBe(1500);
  expect(screen.queryByRole("button", { name: /new messages?|Jump to latest/ })).toBeNull();
});

// S-CH-3
test("scrolling back to the bottom by hand hides the pill, and a streaming draft counts as news", async () => {
  const { api } = show([userItem("a")]);
  const list = screen.getByTestId("transcript-list");
  geometry(list);
  list.scrollTop = 0;
  fireEvent.scroll(list);
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "m", delta: "typing" }));
  expect(await screen.findByRole("button", { name: "Jump to latest" })).toBeInTheDocument();
  list.scrollTop = 1480; // within 40 px of the bottom
  fireEvent.scroll(list);
  expect(screen.queryByRole("button", { name: "Jump to latest" })).toBeNull();
});

test("every seeded session has a transcript that renders", async () => {
  for (const id of ["s-a1", "s-a2", "s-a3", "s-run", "s-wait", "s-perm"]) {
    const api = new FakeApi();
    const { unmount } = renderWithApi(<Transcript sessionId={id} />, api);
    await act(() => useTranscript.getState().fetch(api, id));
    expect(screen.queryByText("No messages yet"), id).toBeNull();
    unmount();
  }
});
