import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { DetailsPane, NOTE_SAVE_MS } from "./DetailsPane";

const SID = "s-a1";

async function renderNote() {
  vi.useFakeTimers();
  const api = new FakeApi();
  const save = vi.spyOn(api, "sessionUpdate");
  const view = renderWithApi(<DetailsPane sessionId={SID} />, api);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  return { ...view, save, note: screen.getByRole("textbox", { name: "Ghi chú" }) };
}

const advance = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
afterEach(() => vi.useRealTimers());

// S-DT-1
test("note_saved_after_pause", async () => {
  const { note, save, unmount } = await renderNote();
  fireEvent.change(note, { target: { value: "first" } });
  await advance(400);
  fireEvent.change(note, { target: { value: "latest" } });
  await advance(799);
  expect(save).not.toHaveBeenCalled();
  await advance(1);
  expect(save).toHaveBeenCalledExactlyOnceWith(SID, { note: "latest" });
  expect(NOTE_SAVE_MS).toBe(800);
  expect(screen.getByText("Đã lưu")).toHaveAttribute("aria-live", "polite");
  fireEvent.blur(note);
  unmount();
  expect(save).toHaveBeenCalledTimes(1);
});

// S-DT-1
test("note_saved_when_pane_closes", async () => {
  const { note, save, unmount } = await renderNote();
  fireEvent.change(note, { target: { value: "closing" } });
  await advance(300);
  expect(save).not.toHaveBeenCalled();
  unmount();
  expect(save).toHaveBeenCalledExactlyOnceWith(SID, { note: "closing" });
  await advance(800);
  expect(save).toHaveBeenCalledTimes(1);
});

// S-DT-1
test("note_save_failure_keeps_text", async () => {
  const { api, note, save } = await renderNote();
  api.failNext("sessionUpdate", "[database] database is locked");
  fireEvent.change(note, { target: { value: "keep this" } });
  await advance(800);
  expect(screen.queryByRole("alert")).toHaveTextContent("Không lưu được ghi chú");
  expect(screen.getByRole("alert")).toHaveTextContent("database is locked");
  expect(note).toHaveValue("keep this");
  expect(screen.queryByText("Đã lưu")).not.toBeInTheDocument();
  fireEvent.blur(note);
  await act(async () => {});
  expect(save).toHaveBeenCalledTimes(2);
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

// S-DT-1
test("successful_note_save_restores_focus_only_from_the_error_block", async () => {
  const { api, note, save } = await renderNote();
  const outside = screen.getByRole("tab", { selected: true });
  for (const moveOutside of [false, true]) {
    api.failNext("sessionUpdate", "[database] database is locked");
    fireEvent.change(note, { target: { value: moveOutside ? "second note" : "first note" } });
    await advance(800);
    const retry = screen.getByRole("button", { name: "Thử lại" });
    act(() => retry.focus());
    expect(retry).toHaveFocus();

    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    save.mockImplementationOnce(async (...args) => {
      await pending;
      return FakeApi.prototype.sessionUpdate.call(api, ...args);
    });
    fireEvent.click(retry);
    if (moveOutside) act(() => outside.focus());
    await act(async () => finish());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(document.activeElement === (moveOutside ? outside : note)).toBe(true);
  }
});

// S-DT-1
test("a reopened pane queues its edit behind the previous save", async () => {
  const { api, note, save, unmount } = await renderNote();
  let finish!: () => void;
  const firstWrite = new Promise<void>(resolve => { finish = resolve; });
  save.mockImplementationOnce(async (...args) => {
    await firstWrite;
    return FakeApi.prototype.sessionUpdate.call(api, ...args);
  });
  fireEvent.change(note, { target: { value: "first" } });
  unmount();

  const reopened = renderWithApi(<DetailsPane sessionId={SID} />, api);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  const reopenedNote = screen.getByRole("textbox", { name: "Ghi chú" });
  expect(reopenedNote).toHaveValue("first");
  fireEvent.change(reopenedNote, { target: { value: "second" } });
  fireEvent.blur(reopenedNote);
  reopened.unmount();
  expect(save).toHaveBeenCalledExactlyOnceWith(SID, { note: "first" });

  await act(async () => finish());
  expect(save).toHaveBeenNthCalledWith(2, SID, { note: "second" });
  expect(api.sessions.find(session => session.id === SID)?.note).toBe("second");
});

// S-DT-1
test("a failed close save is visible when the pane reopens", async () => {
  const { api, note, unmount } = await renderNote();
  api.failNext("sessionUpdate", "[database] database is locked");
  fireEvent.change(note, { target: { value: "keep after closing" } });
  unmount();
  await act(async () => {});

  renderWithApi(<DetailsPane sessionId={SID} />, api);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  expect(screen.getByRole("textbox", { name: "Ghi chú" })).toHaveValue("keep after closing");
  expect(screen.getByRole("alert")).toHaveTextContent("Không lưu được ghi chú");
});
