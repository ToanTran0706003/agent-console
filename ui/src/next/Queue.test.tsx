import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { SendOutcome } from "../bindings/SendOutcome";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { wireStores } from "../state/wire";
import { renderWithApi } from "../test/render";
import { Composer } from "./Composer";

const first = { id: "q1", session_id: "s-run", position: 0, text: "First draft", attachments: ["C:/project/notes.txt"] };
const second = { id: "q2", session_id: "s-wait", position: 0, text: "Second draft", attachments: [] };
const mutations = (api: FakeApi) => api.calls.filter(c => /sessionQueue(Remove|Clear|Resume|SendNow)/.test(c.name));
let disconnect: (() => void) | undefined;

beforeEach(() => setLanguage("en"));
afterEach(() => disconnect?.());

async function show(api: FakeApi) {
  const view = renderWithApi(<Composer sessionId={first.session_id} />, api);
  disconnect = wireStores(api);
  await act(async () => { await useSessions.getState().load(api); });
  return view;
}

test("a delayed queue from the previous destination cannot change which queue is cleared", async () => {
  const api = new FakeApi();
  let resolve!: (items: QueuedMessage[]) => void;
  vi.spyOn(api, "sessionQueueList").mockImplementation(id => id === first.session_id
    ? new Promise(done => { resolve = done; }) : Promise.resolve([second]));
  const { rerender, user } = await show(api);
  rerender(<Composer sessionId={second.session_id} />);
  expect(await screen.findByText(second.text)).toBeVisible();
  await act(async () => resolve([first]));
  expect(screen.queryByText(first.text)).toBeNull();
  await user.click(screen.getByRole("button", { name: "Clear all" }));
  expect(mutations(api)).toEqual([]);
  const dialog = within(screen.getByRole("alertdialog"));
  expect(dialog.getByText(api.sessions.find(s => s.id === second.session_id)!.title)).toBeVisible();
  await user.click(dialog.getByRole("button", { name: "Clear all" }));
  expect(mutations(api)).toEqual([{ name: "sessionQueueClear", args: [second.session_id] }]);
});

test("queue-changed wins over the list already loading for that destination", async () => {
  const api = new FakeApi();
  let resolve!: (items: QueuedMessage[]) => void;
  vi.spyOn(api, "sessionQueueList").mockReturnValue(new Promise(done => { resolve = done; }));
  await show(api);
  const item = { ...first, id: "live", text: "New queue event" };
  act(() => api.emit("queue-changed", { session_id: first.session_id, items: [item] }));
  expect(screen.getByText(item.text)).toBeVisible();
  await act(async () => resolve([first]));
  expect(screen.queryByText(first.text)).toBeNull();
  expect(screen.getByText(item.text)).toBeVisible();
});

test("removal names the destination and attachment, and cancellation leaves the queue intact", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "sessionQueueList").mockResolvedValue([first]);
  const { user } = await show(api);
  const remove = screen.getByRole("button", { name: "Delete" });
  await user.click(remove);
  expect(mutations(api)).toEqual([]);
  const dialog = within(screen.getByRole("alertdialog"));
  expect(dialog.getByText(api.sessions.find(s => s.id === first.session_id)!.title)).toBeVisible();
  expect(dialog.getByText("notes.txt")).toBeVisible();
  const cancel = dialog.getByRole("button", { name: "Cancel" });
  expect(cancel).toHaveFocus();
  await user.click(cancel);
  expect(mutations(api)).toEqual([]);
  expect(screen.getByText(first.text)).toBeVisible();
  expect(remove).toHaveFocus();
});

test("a new queue item invalidates an open clear confirmation", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "sessionQueueList").mockResolvedValue([first]);
  const { user } = await show(api);
  await user.click(screen.getByRole("button", { name: "Clear all" }));
  const dialog = within(screen.getByRole("alertdialog"));
  act(() => api.emit("queue-changed", { session_id: first.session_id, items: [first, { ...first, id: "new" }] }));
  expect(dialog.getByRole("button", { name: "Clear all" })).toBeDisabled();
  expect(mutations(api)).toEqual([]);
});

test("a delayed queued send receipt cannot put a drained message back in the queue", async () => {
  const api = new FakeApi();
  let resolve!: (outcome: SendOutcome) => void;
  vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(done => { resolve = done; }));
  await show(api);
  const box = screen.getByRole("textbox", { name: /Message/ });
  fireEvent.change(box, { target: { value: first.text } });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(screen.getByText(first.text)).toBeVisible();
  act(() => api.emit("queue-changed", { session_id: first.session_id, items: [] }));
  await act(async () => resolve({ type: "queued", queued: first }));
  expect(screen.queryByText(first.text)).toBeNull();
});

test("a second queue action waits for reconciliation after the first one fails", async () => {
  const api = new FakeApi();
  await api.sessionSend(first.session_id, first.text, [], false);
  let reject!: (error: Error) => void;
  const steer = vi.spyOn(api, "sessionQueueSendNow").mockReturnValue(new Promise((_, fail) => { reject = fail; }));
  await show(api);
  fireEvent.click(screen.getByRole("button", { name: "Steer now" }));
  expect(steer).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: "Clear all" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Edit" })).toBeDisabled();
  await act(async () => reject(new Error("[io] Could not send")));
  expect(screen.getByRole("alert")).toHaveTextContent("Could not send");
  expect(screen.getByText(first.text)).toBeVisible();
  expect(screen.getByRole("button", { name: "Steer now" })).toBeEnabled();
  expect(steer).toHaveBeenCalledTimes(1);
  await act(async () => {
    const [item] = await api.sessionQueueList(first.session_id);
    disconnect?.();
    await api.sessionQueueRemove(first.session_id, item!.id);
    api.emit("window-resync", null);
  });
  expect(screen.queryByText(first.text)).toBeNull();
  expect(steer).toHaveBeenCalledTimes(1);
});

test.each([["limit", "Usage limit reached"], ["stopped", "You stopped the turn"]] as const)(
  "the %s hold explains the pause and only resumes on an explicit action",
  async (hold, reason) => {
    const api = new FakeApi();
    await api.sessionSend(first.session_id, first.text, first.attachments, false);
    api.sessions.find(s => s.id === first.session_id)!.queue_hold = hold;
    await show(api);
    expect(screen.getByText("Queue paused")).toBeVisible();
    expect(screen.getByText(reason)).toBeVisible();
    expect(mutations(api)).toEqual([]);
    const resume = screen.getByRole("button", { name: "Resume" });
    fireEvent.click(resume);
    fireEvent.click(resume);
    expect(mutations(api)).toEqual([{ name: "sessionQueueResume", args: [first.session_id] }]);
    await act(async () => {});
    expect(screen.queryByText("Queue paused")).toBeNull();
  },
);
