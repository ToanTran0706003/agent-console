import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { SendOutcome } from "../../bindings/SendOutcome";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useQueue } from "../../state/queue";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUnsent } from "../../state/unsent";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { ChatView } from "../../next/ChatView";
import { SEND_DEADLINE_MS, SENDING_LABEL_AFTER_MS } from "../../state/send";

afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

const box = () => screen.getByRole("textbox", { name: /message|nhắn/i });
const press = (text = "pending message", steer = false) => {
  fireEvent.change(box(), { target: { value: text } });
  fireEvent.keyDown(box(), { key: "Enter", ctrlKey: steer });
};
const advance = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
const pending = () => useUnsent.getState().sendingBySession["s-wait"];
const uuid = expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i);

async function renderChat(id = "s-wait") {
  vi.useFakeTimers();
  const api = new FakeApi(); // deliver owns the deadline, including with this bare Api.
  const view = renderWithApi(<ChatView sessionId={id} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  let resolve!: (outcome: SendOutcome) => void;
  let reject!: (error: Error) => void;
  const answer = new Promise<SendOutcome>((yes, no) => { resolve = yes; reject = no; });
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(answer);
  return { ...view, api, send, resolve, reject };
}

// S-RS-13
test("sending_label_only_after_300ms", async () => {
  await renderChat();
  press();
  await advance(SENDING_LABEL_AFTER_MS - 1);
  expect(screen.queryByText("Đang gửi…")).not.toBeInTheDocument();
  await advance(1);
  expect(screen.getByText("Đang gửi…").closest('[role="status"]')).toHaveAttribute("aria-live", "polite");
  fireEvent.change(box(), { target: { value: "next draft" } });
  expect(screen.getAllByText("Đang gửi…")).toHaveLength(1);
});

// S-RS-13
test("deadline_turns_into_uncertain_with_send_again_and_edit", async () => {
  const { send } = await renderChat();
  press();
  await advance(SEND_DEADLINE_MS);
  expect(screen.getByText("Chưa rõ đã gửi hay chưa")).toBeInTheDocument();
  expect(screen.getByText("Agent có thể đã nhận nội dung này. Gửi lại?")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Gửi lại" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Sửa$/ })).toBeInTheDocument();
  expect(send).toHaveBeenCalledTimes(1);
});

// S-RS-13
test.each(["sent", "queued"] as const)("late_answer_after_uncertain_settles_the_send (%s)", async type => {
  const { resolve } = await renderChat();
  press();
  await advance(SEND_DEADLINE_MS);
  expect(screen.getByText("Chưa rõ đã gửi hay chưa")).toBeInTheDocument();
  const queued = { id: "late-q", session_id: "s-wait", position: 0, text: "pending message", attachments: [] };
  await act(async () => resolve(type === "sent" ? { type } : { type, queued }));
  expect(pending()).toBeUndefined();
  expect(screen.queryByText("Chưa rõ đã gửi hay chưa")).not.toBeInTheDocument();
  if (type === "queued") expect(useQueue.getState().bySession["s-wait"]).toContainEqual(queued);
});

// S-RS-13
test("edit_returns_text_and_frees_the_lock", async () => {
  const { send } = await renderChat();
  act(() => useUnsent.getState().set("s-wait", { text: "  original  ", attachments: ["old.txt"] }));
  fireEvent.keyDown(box(), { key: "Enter" });
  act(() => useUnsent.getState().set("s-wait", { text: "next", attachments: ["old.txt", "new.txt"] }));
  await advance(SEND_DEADLINE_MS);
  fireEvent.click(screen.getByRole("button", { name: /^Sửa$/ }));
  expect(box()).toHaveValue("  original  \nnext");
  expect(box()).toHaveFocus();
  expect(useUnsent.getState().bySession["s-wait"]?.attachments).toEqual(["old.txt", "new.txt"]);
  expect(pending()).toBeUndefined();
  fireEvent.keyDown(box(), { key: "Enter" });
  expect(send).toHaveBeenCalledTimes(2);
  expect(send.mock.calls[1]![4]).not.toBe(send.mock.calls[0]![4]);
});

// S-RS-13
test("send_again_calls_once_more_and_never_by_itself", async () => {
  const { send } = await renderChat();
  press();
  await advance(SEND_DEADLINE_MS * 3);
  expect(send).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "Gửi lại" }));
  expect(send).toHaveBeenCalledTimes(1);
  const retry = within(screen.getByRole("alertdialog")).getByRole("button", { name: "Gửi lại" });
  fireEvent.click(retry);
  fireEvent.click(retry);
  expect(send).toHaveBeenCalledTimes(2);
  await advance(SEND_DEADLINE_MS * 2);
  expect(send).toHaveBeenCalledTimes(2);
  expect(screen.getByRole("button", { name: "Gửi lại" })).toBeInTheDocument();
});

// S-RS-13
test("send_again_reuses_the_client_id", async () => {
  const { send } = await renderChat();
  act(() => useUnsent.getState().set("s-wait", { text: "  same  ", attachments: ["a.txt"] }));
  fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
  expect(send).toHaveBeenCalledWith("s-wait", "same", ["a.txt"], true, uuid);
  await advance(SEND_DEADLINE_MS);
  fireEvent.click(screen.getByRole("button", { name: "Gửi lại" }));
  fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Gửi lại" }));
  expect(send.mock.calls[1]).toEqual(send.mock.calls[0]);
});

// S-RS-13
test("queued_send_shows_above_the_queue_not_in_the_transcript", async () => {
  await renderChat("s-run");
  act(() => useQueue.getState().set("s-run", [{ id: "old", session_id: "s-run", position: 0, text: "already queued", attachments: [] }]));
  press("pending queue");
  expect(within(screen.getByTestId("transcript")).queryByText("pending queue")).not.toBeInTheDocument();
  const optimistic = screen.getByText("pending queue");
  expect(optimistic.compareDocumentPosition(screen.getByText("already queued")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

// S-RS-13
test("late_error_restores_before_new_typing_and_toasts_once", async () => {
  const { reject } = await renderChat();
  press("original");
  fireEvent.change(box(), { target: { value: "next" } });
  await advance(SEND_DEADLINE_MS);
  await act(async () => reject(new Error("late failure")));
  expect(box()).toHaveValue("original\nnext");
  expect(pending()).toBeUndefined();
  expect(useFlash.getState().messages).toHaveLength(1);
});

// S-RS-13
test("old_late_error_does_not_restore_while_retry_is_in_flight", async () => {
  const { send, reject } = await renderChat();
  press();
  await advance(SEND_DEADLINE_MS);
  send.mockReturnValueOnce(new Promise(() => {}));
  fireEvent.click(screen.getByRole("button", { name: "Gửi lại" }));
  fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Gửi lại" }));
  await act(async () => reject(new Error("old failure")));
  expect(pending()?.uncertain).toBe(false);
  expect(box()).toHaveValue("");
  expect(useFlash.getState().messages).toHaveLength(0);
});

// S-RS-13
test.each(["answer", "error"])("late %s after edit cannot change a newer press", async result => {
  const { send, resolve, reject } = await renderChat();
  press("old");
  await advance(SEND_DEADLINE_MS);
  fireEvent.click(screen.getByRole("button", { name: /^Sửa$/ }));
  send.mockReturnValueOnce(new Promise(() => {}));
  press("new");
  const newer = pending();
  await act(async () => result === "answer" ? resolve({ type: "sent" }) : reject(new Error("old failure")));
  expect(pending()).toBe(newer);
  expect(box()).toHaveValue("");
  expect(useFlash.getState().messages).toHaveLength(0);
});

// S-RS-13
test("settled_send_never_gets_an_uncertain_label_later", async () => {
  const { resolve, unmount } = await renderChat();
  press();
  await act(async () => resolve({ type: "sent" }));
  await advance(SEND_DEADLINE_MS * 2);
  expect(screen.queryByText("Đang gửi…")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Gửi lại" })).not.toBeInTheDocument();
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});
