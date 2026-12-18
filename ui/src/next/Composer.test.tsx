import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useHotkey } from "../ui/hotkeys";
import { flushDrafts } from "../state/unsent";
import { renderWithApi } from "../test/render";
import { Composer } from "./Composer";
import css from "./Chat.css?raw";

const sessionId = "s-wait";
const saveError = "Draft could not be saved. Keep this window open and retry.";
const loadError = "Saved data could not be loaded. Changes will not be saved until loading succeeds.";

async function show(api = new FakeApi(), shortcut?: () => void) {
  function Shortcut() {
    useHotkey("ctrl+k", shortcut ?? (() => {}), { allowInInput: true });
    return null;
  }
  const view = renderWithApi(<><Composer sessionId={sessionId} />{shortcut && <Shortcut />}</>, api);
  await act(async () => {
    setLanguage("en");
    await useSessions.getState().load(api);
    await useSettings.getState().load(api);
  });
  return { ...view, box: screen.getByRole("textbox", { name: /message/i }) };
}

afterEach(() => { setLanguage("vi"); });
test.each([[true, false], [true, true], [false, false], [false, true]] as const)(
  "vietnamese_chat_ime_never_sends_composition_enter (enter_queues=%s, ctrl=%s)", async (enterQueues, ctrlKey) => {
  const api = new FakeApi();
  api.seed.settings.chat.enter_queues = enterQueues;
  api.seed.sessions.find(s => s.id === sessionId)!.state = "working";
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  const stop = vi.spyOn(api, "sessionStop");
  const shortcut = vi.fn();
  const { box } = await show(api, shortcut);
  box.focus();
  const enter = (extra = {}) => fireEvent.keyDown(box, { key: "Enter", code: "Enter", ...extra });
  const draft = "Tiếng Việt đang soạn";
  const untouched = () => {
    expect(send).not.toHaveBeenCalled();
    expect(stop).not.toHaveBeenCalled();
    expect(shortcut).not.toHaveBeenCalled();
    expect(box).toHaveValue(draft);
  };
  fireEvent.compositionStart(box);
  fireEvent.compositionUpdate(box, { data: draft });
  fireEvent.change(box, { target: { value: draft } });
  enter();
  enter({ ctrlKey: true, isComposing: true });
  fireEvent.keyDown(box, { key: "k", ctrlKey: true });
  untouched();
  fireEvent.compositionEnd(box, { data: draft });
  fireEvent.keyUp(box, { key: "Control" });
  enter({ repeat: true });
  fireEvent.keyDown(box, { key: "k", ctrlKey: true, repeat: true });
  untouched();
  fireEvent.keyUp(box, { key: "Enter", code: "Enter" });

  fireEvent.compositionStart(box);
  fireEvent.compositionEnd(box, { data: draft });
  enter({ keyCode: 229, ctrlKey: true });
  enter({ repeat: true, ctrlKey: true });
  untouched();
  fireEvent.keyUp(box, { key: "Enter", code: "Enter" });

  fireEvent.compositionStart(box);
  fireEvent.keyDown(box, { key: "Escape" });
  fireEvent.compositionEnd(box, { data: "" });
  fireEvent.keyUp(box, { key: "Escape" });
  untouched();
  enter({ repeat: true });
  untouched();
  fireEvent.compositionStart(box);
  box.blur();
  box.focus();
  enter({ ctrlKey });
  expect(send).toHaveBeenCalledTimes(1);
  expect(send.mock.calls[0]?.slice(0, 4)).toEqual([sessionId, draft, [], enterQueues === ctrlKey]);
});
test("composition Escape cancels the IME before the empty composer can stop the agent", async () => {
  const api = new FakeApi();
  api.seed.sessions.find(s => s.id === sessionId)!.state = "working";
  const stop = vi.spyOn(api, "sessionStop").mockReturnValue(new Promise(() => {}));
  const { box } = await show(api);
  box.focus();
  fireEvent.compositionStart(box);
  fireEvent.keyDown(box, { key: "Escape" });
  fireEvent.compositionEnd(box, { data: "" });
  fireEvent.keyDown(box, { key: "Escape", repeat: true });
  fireEvent.keyUp(box, { key: "Escape" });
  expect(stop).not.toHaveBeenCalled();
  fireEvent.keyDown(box, { key: "Escape" });
  expect(stop).toHaveBeenCalledExactlyOnceWith(sessionId);
});
test("composer_details_show_machine_and_branch_only", async () => {
  const { container } = await show();
  const details = container.querySelector(".composer-location")!;
  expect(details.querySelector(".prompt-host")).toBeVisible();
  expect(details.querySelector(".prompt-branch")).toBeVisible();
  expect(details.querySelector(".prompt-dir")).toBeNull();
});
test.each(["claude", "codex", "blank"] as const)("composer identity for %s", async agent => {
  const api = new FakeApi();
  api.seed.sessions.find(s => s.id === sessionId)!.agent = agent;
  const { container } = await show(api);
  expect(container.querySelector(".compose")).toHaveAttribute("data-agent", agent);
  if (agent === "blank") {
    expect(css).toMatch(/\.chat \.compose \{[^}]*box-shadow: none/);
    expect(css).not.toContain('data-agent="blank"');
  } else {
    expect(css).toMatch(new RegExp(`\\.compose\\[data-agent="${agent}"\\] \\{[^}]*box-shadow: var\\(--glow-${agent}\\)`));
  }
});
test("send is disabled while the waiting editor is empty", async () => {
  const { box } = await show();
  expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
  fireEvent.change(box, { target: { value: "Ready" } });
  expect(screen.getByRole("button", { name: "Send" })).toBeEnabled();
});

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
