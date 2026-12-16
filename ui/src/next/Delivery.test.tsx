import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
import { renderWithApi } from "../test/render";
import { ChatView } from "./ChatView";

const id = "s-wait";
const deliveries = (api: FakeApi) => api.calls.filter(c => /delivery(Retry|Discard)/.test(c.name));

beforeEach(() => setLanguage("en"));

async function show(api: FakeApi) {
  const view = renderWithApi(<ChatView sessionId={id} />, api);
  await act(async () => { await useSessions.getState().load(api); });
  await act(async () => {
    await useTranscript.getState().fetch(api, id);
  });
  return view;
}

test("a rejected send restores the draft and waits for the user", async () => {
  const api = new FakeApi();
  await show(api);
  const send = vi.spyOn(api, "sessionSend").mockRejectedValue(new Error("[invalid] rejected by agent"));
  const box = screen.getByRole("textbox", { name: /Message/ });
  fireEvent.change(box, { target: { value: "Keep the rejected draft" } });
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(box).toHaveValue("Keep the rejected draft"));
  expect(send).toHaveBeenCalledTimes(1);
  expect(deliveries(api)).toEqual([]);
});

test("a failed delivery stays in the transcript when discard is cancelled", async () => {
  const api = new FakeApi();
  api.holdNextReceipt = true;
  await api.sessionSend(id, "Rejected message", ["notes.txt"], true);
  api.deliveries[0]!.item.state = "failed";
  const { user } = await show(api);
  const transcript = within(screen.getByTestId("transcript"));
  expect(transcript.getByText("Rejected message")).toBeVisible();
  expect(transcript.getByText("Could not send")).toBeVisible();
  expect(transcript.queryByRole("button", { name: "Discard" })).toBeNull();
  const dock = within(screen.getByRole("region", { name: "Message queue" }));
  await user.click(dock.getByRole("button", { name: "Discard" }));
  expect(deliveries(api)).toEqual([]);
  const dialog = within(screen.getByRole("alertdialog"));
  expect(dialog.getByText("notes.txt")).toBeVisible();
  await user.click(dialog.getByRole("button", { name: "Cancel" }));
  expect(transcript.getByText("Could not send")).toBeVisible();
  expect(dock.getByText("Could not send")).toBeVisible();
  expect(deliveries(api)).toEqual([]);
});

test("a recovery confirmation loads attachments outside the visible transcript page", async () => {
  const api = new FakeApi();
  api.holdNextReceipt = true;
  await api.sessionSend(id, "Older message", ["older-report.csv"], true);
  const seq = api.deliveries[0]!.seq;
  vi.spyOn(api, "sessionOpen").mockResolvedValue({ items: [], has_more: true });
  const { user } = await show(api);
  expect(within(screen.getByTestId("transcript")).queryByText("Older message")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Send again" }));
  const dialog = within(screen.getByRole("alertdialog"));
  expect(await dialog.findByText("older-report.csv")).toBeVisible();
  expect(api.calls.filter(c => c.name === "sessionTranscriptItem")).toEqual([{ name: "sessionTranscriptItem", args: [id, seq] }]);
  expect(deliveries(api)).toEqual([]);
});
test("an uncertain delivery retries once after confirmation and reconciles on reconnect", async () => {
  const api = new FakeApi();
  api.holdNextReceipt = true;
  await api.sessionSend(id, "Uncertain message", ["report.csv"], true);
  const attempted = api.deliveries[0]!.item.id;
  await show(api);
  const transcript = within(screen.getByTestId("transcript"));
  expect(transcript.getByText("Not sure it was sent")).toBeVisible();
  expect(deliveries(api)).toEqual([]);
  const finish = vi.spyOn(api, "deliveryRetry").mockImplementation(async () => {
    api.deliveries = [];
    return { id: "delivered", session_id: id, state: "delivered", request_id: null, error: null };
  });
  const dock = within(screen.getByRole("region", { name: "Message queue" }));
  expect(transcript.queryByRole("button", { name: "Send again" })).toBeNull();
  fireEvent.click(dock.getByRole("button", { name: "Send again" }));
  const dialog = within(screen.getByRole("alertdialog"));
  expect(dialog.getByText(api.sessions.find(s => s.id === id)!.title)).toBeVisible();
  expect(dialog.getByText("report.csv")).toBeVisible();
  const retry = dialog.getByRole("button", { name: "Send again" });
  fireEvent.click(retry);
  fireEvent.click(retry);
  expect(finish).toHaveBeenCalledExactlyOnceWith(attempted);
  await act(async () => { api.emit("window-resync", null); });
  expect(transcript.queryByText("Not sure it was sent")).toBeNull();
  expect(screen.queryByRole("region", { name: "Message queue" })).toBeNull();
  expect(transcript.getAllByText("Uncertain message")).toHaveLength(1);
  expect(finish).toHaveBeenCalledTimes(1);
});
