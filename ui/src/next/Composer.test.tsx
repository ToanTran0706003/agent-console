import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { flushDrafts } from "../state/unsent";
import { renderWithApi } from "../test/render";
import { Composer } from "./Composer";

const sessionId = "s-wait";
const saveError = "Draft could not be saved. Keep this window open and retry.";
const loadError = "Saved data could not be loaded. Changes will not be saved until loading succeeds.";

async function show(api = new FakeApi()) {
  const view = renderWithApi(<Composer sessionId={sessionId} />, api);
  await act(async () => {
    setLanguage("en");
    await useSessions.getState().load(api);
  });
  return { ...view, box: screen.getByRole("textbox", { name: /message/i }) };
}

afterEach(() => { setLanguage("vi"); });

test("a failed draft save keeps the text and can be retried from the composer", async () => {
  const api = new FakeApi();
  const { box, user } = await show(api);
  api.failNext("draftPut", "disk full");
  fireEvent.change(box, { target: { value: "keep this draft" } });
  await act(async () => { await flushDrafts(); });
  expect(screen.getByText(saveError)).toBeVisible();
  expect(box).toHaveValue("keep this draft");
  await user.click(screen.getByRole("button", { name: "Retry save" }));
  await waitFor(() => expect(screen.queryByText(saveError)).toBeNull());
  expect(await api.draftGet("session", sessionId)).toMatchObject({ text: "keep this draft", revision: 1 });
});

test("a failed draft load is visible and never writes over SQLite", async () => {
  const api = new FakeApi();
  api.failNext("draftGet", "disk unavailable");
  const { box } = await show(api);
  expect(await screen.findByText(loadError)).toBeVisible();
  fireEvent.change(box, { target: { value: "new edits stay here" } });
  await act(async () => { await flushDrafts(); });
  expect(box).toHaveValue("new edits stay here");
  expect(api.calls.filter(call => call.name === "draftPut" || call.name === "draftRemove")).toEqual([]);
});

test("a missing restored attachment keeps its chip, warning and remove control", async () => {
  const api = new FakeApi();
  const path = "D:/work/requirements.md";
  api.chatImagesGone.add(path);
  await api.draftPut({ kind: "session", session_id: sessionId, text: "", attachments: [path], revision: 1 });
  const { user } = await show(api);
  const warning = "Attachment unavailable: D:/work/requirements.md. Choose it again or remove it.";
  expect(await screen.findByText(warning)).toBeVisible();
  const remove = screen.getByRole("button", { name: "Remove requirements.md" });
  expect(remove).toBeVisible();
  await user.click(remove);
  expect(screen.queryByText(warning)).toBeNull();
  await act(async () => { await flushDrafts(); });
  expect(await api.draftGet("session", sessionId)).toBeNull();
});
