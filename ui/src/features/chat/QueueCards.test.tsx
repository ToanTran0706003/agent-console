import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { QueueHold } from "../../bindings/QueueHold";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { QueueCards } from "./QueueCards";

let off: (() => void) | undefined;
beforeEach(() => setLanguage("en"));
afterEach(() => {
  off?.();
  off = undefined;
});

/** The queue of s-run, two messages waiting, held for `hold`'s reason (or not held). */
async function shown(hold?: QueueHold) {
  const api = new FakeApi();
  for (const text of ["one", "two"]) await api.sessionSend("s-run", text, [], false);
  Object.assign(api.sessions.find(s => s.id === "s-run")!, { queue_hold: hold });
  const view = renderWithApi(<QueueCards sessionId="s-run" onEdit={() => {}} />, api);
  off = wireStores(api);
  await act(async () => { await useSessions.getState().load(api); });
  return view;
}
const cards = () => [...document.querySelectorAll(".qc .qt")].map(e => e.textContent);

// S-CH-20: a held queue says why (a limit, a failed turn, Stop) and offers Resume, which sends the first message and
// ends the hold; Clear all stays. Without a hold the header is the usual one, with no Resume.
test("the_held_queue_says_why_and_resumes", async () => {
  const { api, user, unmount } = await shown("limit");
  expect(await screen.findByText("2 queued, paused: usage limit reached")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Clear all" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Resume" }));
  expect(api.calls.filter(c => c.name.startsWith("sessionQueue")).at(-1)).toEqual({ name: "sessionQueueResume", args: ["s-run"] });
  expect(cards()).toEqual(["two"]);
  expect(screen.getByText("1 queued, sent when the agent finishes its turn")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
  unmount();
  off?.();

  const failed = await shown("failed");
  expect(await screen.findByText("2 queued, paused: the last turn failed")).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(screen.getByText("2 tin nhắn đang chờ, đã tạm dừng vì lượt trước gặp lỗi")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Gửi tiếp" })).toBeInTheDocument();
  act(() => setLanguage("en"));
  failed.unmount();
  off?.();

  const stopped = await shown("stopped");
  expect(await screen.findByText("2 queued, paused: you stopped the turn")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Resume" })).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(screen.getByText("2 tin nhắn đang chờ, đã tạm dừng vì bạn đã dừng lượt")).toBeInTheDocument();
  act(() => setLanguage("en"));
  stopped.unmount();
  off?.();

  await shown();
  expect(await screen.findByText("2 queued, sent when the agent finishes its turn")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
});
