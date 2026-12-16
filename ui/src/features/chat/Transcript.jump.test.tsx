import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Transcript } from "../../next/Transcript";

const sessionId = "s-run";
let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
});

function showScrolledUp(historySize = 1) {
  setLanguage("vi");
  const api = new FakeApi();
  const { user } = renderWithApi(<Transcript sessionId={sessionId} />, api);
  off = wireStores(api);
  let seq = 0;
  const item = (event: AgentEvent) => ({ seq: ++seq, at: "2026-11-18T09:00:00Z", event });
  const notice = (): AgentEvent => ({ type: "notice", text: "A notice" });
  act(() => useTranscript.getState().load(sessionId, Array.from({ length: historySize }, () => item(notice()))));
  const list = screen.getByRole("log");
  Object.defineProperties(list, { scrollHeight: { value: 2000 }, clientHeight: { value: 500 } });
  const scrollTo = (top: number) => {
    list.scrollTop = top;
    fireEvent.scroll(list);
  };
  const append = (...events: AgentEvent[]) => act(() => {
    for (const event of events) api.emit("transcript-appended", { session_id: sessionId, item: item(event) });
  });
  const appendNotices = (n: number) => append(...Array.from({ length: n }, notice));
  scrollTo(0);
  return { api, user, list, scrollTo, append, appendNotices };
}

// S-CH-3
test("counts arrivals in Vietnamese and uses English singular and plural", () => {
  const { appendNotices } = showScrolledUp();
  act(() => setLanguage("en"));
  appendNotices(1);
  expect(screen.getByRole("button", { name: "1 new message" })).toBeInTheDocument();
  appendNotices(2);
  expect(screen.getByRole("button", { name: "3 new messages" })).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(screen.getByRole("button", { name: "3 tin mới" })).toBeInTheDocument();
});

// S-CH-3
test("counts a streamed draft once when it is stored", async () => {
  const { api, append } = showScrolledUp();
  act(() => api.emit("assistant-delta", { session_id: sessionId, id: "draft", delta: "First" }));
  act(() => api.emit("assistant-delta", { session_id: sessionId, id: "draft", delta: " words" }));
  expect(await screen.findByRole("button", { name: "Tới mới nhất" })).toBeInTheDocument();
  append({ type: "assistant_text", id: "draft", text: "First words" });
  expect(screen.getByRole("button", { name: "1 tin mới" })).toBeInTheDocument();
});

// S-CH-3
test("jumping resets the count and focuses the transcript", async () => {
  const { user, list, scrollTo, appendNotices } = showScrolledUp();
  appendNotices(3);
  await user.click(screen.getByRole("button", { name: "3 tin mới" }));
  expect(screen.queryByRole("button", { name: /tin mới|Tới mới nhất/ })).toBeNull();
  expect(list).toHaveFocus();
  scrollTo(0);
  appendNotices(1);
  expect(screen.getByRole("button", { name: "1 tin mới" })).toBeInTheDocument();
});

// S-CH-3
test("scrolling to the bottom resets the count", () => {
  const { scrollTo, appendNotices } = showScrolledUp();
  appendNotices(3);
  scrollTo(1500);
  expect(screen.queryByRole("button", { name: /tin mới|Tới mới nhất/ })).toBeNull();
  appendNotices(2);
  scrollTo(0);
  appendNotices(1);
  expect(screen.getByRole("button", { name: "1 tin mới" })).toBeInTheDocument();
});

// S-CH-3
test("caps the displayed count at 99+", () => {
  const { appendNotices } = showScrolledUp();
  appendNotices(99);
  expect(screen.getByRole("button", { name: "99 tin mới" })).toBeInTheDocument();
  appendNotices(21);
  expect(screen.getByRole("button", { name: "99+ tin mới" })).toBeInTheDocument();
  act(() => setLanguage("en"));
  expect(screen.getByRole("button", { name: "99+ new messages" })).toBeInTheDocument();
});

// S-CH-3
test("showing earlier messages leaves the count intact", () => {
  const { appendNotices } = showScrolledUp(201);
  appendNotices(1);
  fireEvent.click(screen.getByRole("button", { name: "Hiện 2 tin cũ hơn" }));
  expect(screen.queryByRole("button", { name: /tin cũ hơn/ })).toBeNull();
  expect(screen.getByRole("button", { name: "1 tin mới" })).toBeInTheDocument();
});

// S-CH-3
test("counts one block for a tool run as its events arrive", () => {
  const { append } = showScrolledUp();
  append({ type: "tool_started", id: "tool", name: "Bash", input: { command: "pwd" } });
  append({ type: "tool_finished", id: "tool", ok: true, output_preview: "done" });
  expect(screen.getByRole("button", { name: "1 tin mới" })).toBeInTheDocument();
});

// S-CH-3: re-opening the same session re-fetches its transcript as new objects; the arrivals still count
test("counts arrivals that come with a re-fetch of the same session", () => {
  showScrolledUp();
  const at = "2026-11-18T09:00:00Z";
  act(() => useTranscript.getState().load(sessionId, [1, 2].map(seq => ({ seq, at, event: { type: "notice" as const, text: "A notice" } }))));
  expect(screen.getByRole("button", { name: "1 tin mới" })).toBeInTheDocument();
});
