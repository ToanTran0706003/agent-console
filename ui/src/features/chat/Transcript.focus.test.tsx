import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Transcript } from "../../next/Transcript";

let off: (() => void) | undefined;
beforeEach(() => setLanguage("en"));
afterEach(() => {
  off?.();
  off = undefined;
});

/** `n` alternating questions and answers in the store of `s-run`. */
function show(n: number) {
  const api = new FakeApi();
  const view = renderWithApi(<Transcript sessionId="s-run" />, api);
  off = wireStores(api);
  const items: TranscriptItem[] = Array.from({ length: n }, (_, i) => ({
    seq: i + 1,
    at: "2026-11-18T09:00:00Z",
    event: i % 2 ? { type: "assistant_text", id: `a${i}`, text: `answer ${i}` } : { type: "user_message", text: `question ${i}`, attachments: [], steered: false },
  }));
  act(() => useTranscript.getState().load("s-run", items));
  return view;
}

// S-CH-3
test("the last press of 'Show N earlier messages' gives the focus to the transcript, not to the page", async () => {
  const { user } = show(450);
  await user.click(screen.getByRole("button", { name: "Show 200 earlier messages" }));
  expect(screen.getByRole("button", { name: "Show 50 earlier messages" })).toHaveFocus(); // still there: the focus stays on it
  await user.click(screen.getByRole("button", { name: "Show 50 earlier messages" }));
  expect(screen.queryByRole("button", { name: /earlier messages/ })).toBeNull();
  expect(screen.getByTestId("transcript-list")).toHaveFocus();
});

// S-CH-3
test("'Jump to latest' gives the focus to the transcript as it goes away", async () => {
  const { api, user } = show(2);
  const list = screen.getByTestId("transcript-list");
  const size = { scrollHeight: 2000, clientHeight: 500 };
  Object.defineProperty(list, "scrollHeight", { configurable: true, get: () => size.scrollHeight });
  Object.defineProperty(list, "clientHeight", { configurable: true, get: () => size.clientHeight });
  list.scrollTop = 0;
  fireEvent.scroll(list);
  act(() => api.emit("transcript-appended", { session_id: "s-run", item: { seq: 99, at: "2026-11-18T09:00:00Z", event: { type: "assistant_text", id: "m:9", text: "news" } } }));
  await user.click(screen.getByRole("button", { name: "1 new message" }));
  expect(screen.queryByRole("button", { name: /new messages?|Jump to latest/ })).toBeNull();
  expect(list).toHaveFocus();
});
