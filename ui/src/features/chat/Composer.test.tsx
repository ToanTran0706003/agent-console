import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTranscript } from "../../state/transcript";
import { flushDrafts, useUnsent } from "../../state/unsent";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { useOverlayStore } from "../../ui/overlay";
import { useUi } from "../../state/ui";
import { ChatView } from "./ChatView";

let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
});

/** The chat view of `sessionId` with the stores `App` would have loaded; `wired` also gives it the core's events, as `App` does. */
async function renderChat(sessionId: string, { api = new FakeApi(), wired = false } = {}) {
  const view = renderWithApi(<ChatView sessionId={sessionId} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  if (wired) off = wireStores(api);
  return view;
}

/** The newest command, leaving out the picture reads an attachment's tile makes (S-IMG-1). */
const lastCall = (api: FakeApi) => api.calls.filter(c => c.name !== "chatImage").at(-1);

const box = () => screen.getByRole("textbox", { name: /message|nhắn/i }) as HTMLTextAreaElement;

// S-RS-13
test("own_message_visible_before_the_core_answers", async () => {
  const { api } = await renderChat("s-wait");
  vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  fireEvent.change(box(), { target: { value: "visible in this press" } });
  fireEvent.keyDown(box(), { key: "Enter" });
  expect(within(screen.getByTestId("transcript")).getByText("visible in this press")).toBeInTheDocument();
  expect(box()).toHaveValue("");
});

// S-RS-13
test("pending_message_hides_empty_transcript_prompt", async () => {
  const { api } = await renderChat("s-wait");
  vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  act(() => useTranscript.getState().load("s-wait", []));
  const transcript = screen.getByTestId("transcript");
  expect(transcript.querySelector(".chat-empty")).not.toBeNull();
  fireEvent.change(box(), { target: { value: "first message" } });
  fireEvent.keyDown(box(), { key: "Enter" });
  expect(within(transcript).getByText("first message")).toBeInTheDocument();
  expect(transcript.querySelector(".chat-empty")).toBeNull();
});

// S-RS-13
test("second_enter_keeps_text_and_says_why", async () => {
  const { api } = await renderChat("s-wait");
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  fireEvent.change(box(), { target: { value: "first" } });
  fireEvent.keyDown(box(), { key: "Enter" });
  fireEvent.change(box(), { target: { value: "second" } });
  fireEvent.keyDown(box(), { key: "Enter" });
  expect(box()).toHaveValue("second");
  expect(send).toHaveBeenCalledTimes(1);
  expect(screen.getByText("Đang gửi tin trước…")).toBeInTheDocument();
});

const copiedFiles = () => ({
  files: [new File(["content"], "notes.txt")],
  items: [],
});

// S-CH-4
test("pasting copied files consumes the paste and adds each returned path once", async () => {
  const { api } = await renderChat("s-wait");
  api.clipboardPaths = ["C:\\w\\notes.txt", "C:\\w\\assets", "C:\\w\\notes.txt"];
  fireEvent.change(box(), { target: { value: "existing draft" } });

  expect(fireEvent.paste(box(), { clipboardData: copiedFiles() })).toBe(false);

  expect(await screen.findByText("notes.txt")).toBeInTheDocument();
  expect(screen.getAllByText("notes.txt")).toHaveLength(1);
  expect(screen.getByText("assets")).toBeInTheDocument();
  expect(api.calls.filter(c => c.name === "attachmentsFromClipboard")).toEqual([
    { name: "attachmentsFromClipboard", args: [] },
  ]);
  expect(box()).toHaveValue("existing draft");
});

// S-CH-4
test("pasting a clipboard image item attaches its saved path without a file list", async () => {
  const { api } = await renderChat("s-wait");
  api.clipboardPaths = ["C:\\data\\pasted\\shot.png"];

  expect(fireEvent.paste(box(), {
    clipboardData: { files: [], items: [{ kind: "file", type: "image/png" }] },
  })).toBe(false);
  expect(await screen.findByText("shot.png")).toBeInTheDocument();
});

// S-CH-4
test("pasting plain text leaves the browser's default paste alone", async () => {
  const { api } = await renderChat("s-wait");

  expect(fireEvent.paste(box(), {
    clipboardData: { files: [], items: [{ kind: "string", type: "text/plain" }] },
  })).toBe(true);
  expect(api.calls.some(c => c.name === "attachmentsFromClipboard")).toBe(false);
});

// S-CH-4: Excel and Word put a picture of the selection next to its text; the text is what the user meant
test("text with a picture next to it (Excel cells) pastes as text and never reads the native clipboard", async () => {
  const { api } = await renderChat("s-wait");
  const picture = new File(["png"], "image.png", { type: "image/png" });

  expect(fireEvent.paste(box(), {
    clipboardData: {
      files: [picture],
      items: [{ kind: "string", type: "text/plain" }, { kind: "file", type: "image/png" }],
      getData: (type: string) => type === "text/plain" ? "Mã\tSố lượng\nA1\t3" : "",
    },
  })).toBe(true);
  expect(api.calls.some(c => c.name === "attachmentsFromClipboard")).toBe(false);
});

// S-CH-4
test("an image without text (a screenshot) reads the native clipboard", async () => {
  const { api } = await renderChat("s-wait");
  api.clipboardPaths = ["C:\\data\\pasted\\screen.png"];

  expect(fireEvent.paste(box(), {
    clipboardData: {
      files: [new File(["png"], "image.png", { type: "image/png" })],
      items: [{ kind: "file", type: "image/png" }],
      getData: () => "",
    },
  })).toBe(false);
  expect(await screen.findByText("screen.png")).toBeInTheDocument();
});

// S-CH-4
test("a clipboard command rejection flashes its message and permits retry", async () => {
  const { api } = await renderChat("s-wait");
  api.failNext("attachmentsFromClipboard", "the clipboard is busy");

  await act(async () => {
    fireEvent.paste(box(), { clipboardData: copiedFiles() });
  });
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "the clipboard is busy" });

  api.clipboardPaths = ["C:\\w\\retry.txt"];
  fireEvent.paste(box(), { clipboardData: copiedFiles() });
  expect(await screen.findByText("retry.txt")).toBeInTheDocument();
});

// S-CH-4
test("a pending clipboard operation consumes another file paste without calling again", async () => {
  const { api, container } = await renderChat("s-wait");
  let finish!: (paths: string[]) => void;
  const pending = new Promise<string[]>(resolve => { finish = resolve; });
  const readClipboard = vi.spyOn(api, "attachmentsFromClipboard").mockReturnValueOnce(pending);

  expect(fireEvent.paste(box(), { clipboardData: copiedFiles() })).toBe(false);
  expect(fireEvent.paste(box(), { clipboardData: copiedFiles() })).toBe(false);
  expect(readClipboard).toHaveBeenCalledTimes(1);

  await act(async () => finish([]));
  expect(container.querySelector(".catts")).toBeNull();
});

// S-CH-4: the composer is remounted when the chat comes back from a file page; the pending read still counts
test("a composer mounted again while a clipboard read is pending does not read again", async () => {
  const api = new FakeApi();
  let finish!: (paths: string[]) => void;
  const pending = new Promise<string[]>(resolve => { finish = resolve; });
  const readClipboard = vi.spyOn(api, "attachmentsFromClipboard").mockReturnValueOnce(pending);
  const first = await renderChat("s-wait", { api });
  fireEvent.paste(box(), { clipboardData: copiedFiles() });
  first.unmount();

  await renderChat("s-wait", { api });
  fireEvent.paste(box(), { clipboardData: copiedFiles() });
  expect(readClipboard).toHaveBeenCalledTimes(1);
  await act(async () => finish([]));
});

// S-CH-4
test("file paste during IME composition is left to the browser", async () => {
  const { api } = await renderChat("s-wait");
  fireEvent.compositionStart(box());

  expect(fireEvent.paste(box(), { clipboardData: copiedFiles() })).toBe(true);
  expect(api.calls.some(c => c.name === "attachmentsFromClipboard")).toBe(false);

  fireEvent.compositionEnd(box());
  api.clipboardPaths = ["C:\\w\\notes.txt"];
  fireEvent.paste(box(), { clipboardData: copiedFiles() });
  expect(await screen.findByText("notes.txt")).toBeInTheDocument();
});

// S-CH-4, S-CH-8: P4 C4: a single bordered composer owns all controls, with the hint below.
test("composer contains textarea, attachments and toolbar actions in one surface", async () => {
  const { container, api } = await renderChat("s-run");
  act(() => api.dropFiles(["C:\\w\\a.png"]));
  const compose = container.querySelector(".compose")!;
  expect(compose).toContainElement(box());
  expect(compose).toContainElement(screen.getByRole("button", { name: "Đính kèm tệp" }));
  expect(compose).toContainElement(screen.getByRole("button", { name: "Gửi" }));
  expect(compose).toContainElement(container.querySelector(".ctools"));
  expect(compose).toContainElement(container.querySelector(".catts"));
  expect(box()).toHaveAttribute("rows", "1");
  expect(container.querySelector(".composer > .cstate")).toBeNull();
  fireEvent.change(box(), { target: { value: "draft" } });
  const hint = container.querySelector(".composer > .cstate")!;
  expect(compose.nextElementSibling).toHaveClass("composer-location");
  expect(compose.nextElementSibling?.nextElementSibling).toBe(hint);
  expect(hint.querySelector("i")).toBeNull();
});

// S-CH-4, S-GL-6
test("send_is_a_button_in_tab_order", async () => {
  const { user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("hi");
  for (let i = 0; i < 6 && document.activeElement !== screen.getByRole("button", { name: "Gửi" }); i++) await user.tab();
  expect(screen.getByRole("button", { name: "Gửi" })).toHaveFocus();
});

// S-CH-4
test("the box is named after the agent, and a Codex session says so", async () => {
  await renderChat("s-wait");
  expect(box()).toHaveAttribute("placeholder", "Nhắn cho Claude Code…");
  expect(screen.getByRole("button", { name: "Đính kèm tệp" })).toBeInTheDocument();
});

// S-CH-4
test("enter sends, shift+enter adds a newline, and the box is empty after", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.type(box(), "a{Shift>}{Enter}{/Shift}b{Enter}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionSend", args: ["s-wait", "a\nb", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
  expect(box()).toHaveValue("");
});

// S-CH-6
test("enter_queues_when_working and ctrl_enter steers", async () => {
  const { api, user } = await renderChat("s-run");
  await user.type(box(), "later{Enter}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionSend", args: ["s-run", "later", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
  expect(await screen.findByText("later")).toBeInTheDocument(); // the queue card
  await user.type(box(), "now{Control>}{Enter}{/Control}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionSend", args: ["s-run", "now", [], true, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
  await user.type(box(), "and this{Meta>}{Enter}{/Meta}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionSend", args: ["s-run", "and this", [], true, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
});

test("the text is trimmed, a message of white space is not sent, and the button says so", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.type(box(), "   {Enter}");
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
  expect(screen.getByRole("button", { name: "Gửi" })).toBeDisabled();
  await user.type(box(), "  spaced out \n{Enter}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionSend", args: ["s-wait", "spaced out", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
});

test("an Enter that confirms an IME composition (Telex, VNI) does not send", async () => {
  const { api } = await renderChat("s-wait");
  fireEvent.change(box(), { target: { value: "xin chào" } });
  fireEvent.keyDown(box(), { key: "Enter", isComposing: true });
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
  expect(box()).toHaveValue("xin chào");
});

test("a send that fails keeps what was typed and says why", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api });
  api.failNext("sessionSend", "agent exited");
  await user.type(box(), "keep me{Enter}");
  expect(box()).toHaveValue("keep me");
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "agent exited" });
});

// S-CH-16
test("pending_send_survives_reload_until_acknowledged", async () => {
  const { api } = await renderChat("s-wait");
  let finish!: () => void;
  const ack = new Promise<void>(resolve => { finish = resolve; });
  vi.spyOn(api, "sessionSend").mockImplementationOnce(async () => {
    await ack;
    return { type: "sent" };
  });
  const reloadedText = async () => {
    vi.resetModules();
    const { useUnsent: restored } = await import("../../state/unsent");
    return restored.getState().bySession["s-wait"]?.text;
  };

  fireEvent.change(box(), { target: { value: "sending" } });
  fireEvent.keyDown(box(), { key: "Enter" });
  expect(box()).toHaveValue("");
  expect(await reloadedText()).toBe("sending");
  fireEvent.change(box(), { target: { value: "sending again" } });
  flushDrafts(); // A real reload flushes typed drafts on pagehide; Send above must persist without this.
  expect(await reloadedText()).toBe("sending\nsending again");
  await act(async () => finish());
  flushDrafts();
  expect(await reloadedText()).toBe("sending again");
  expect(box()).toHaveValue("sending again");
});

// S-CH-16
test("typing_past_draft_cap_keeps_all_visible_text", async () => {
  await renderChat("s-wait");
  const text = "x".repeat(200_000) + "🐙tail";
  fireEvent.change(box(), { target: { value: text } });
  expect(box().value.length).toBe(text.length);
  expect(box()).toHaveValue(text);
  expect(useUnsent.getState().bySession["s-wait"]?.text).toBe(text);
});

// S-CH-16
test("failed_send_restores_full_text_and_new_input_past_draft_cap", async () => {
  const { api } = await renderChat("s-wait");
  let fail!: (error: Error) => void;
  vi.spyOn(api, "sessionSend").mockReturnValueOnce(new Promise((_, reject) => { fail = reject; }));
  const original = "x".repeat(200_000) + "🐙";
  fireEvent.change(box(), { target: { value: original } });
  fireEvent.keyDown(box(), { key: "Enter" });
  fireEvent.change(box(), { target: { value: "new input" } });
  await act(async () => fail(new Error("send failed")));
  expect(box().value.length).toBe(original.length + 1 + "new input".length);
  expect(box()).toHaveValue(original + "\nnew input");
});

// S-CH-16
test("a send failure does not restore a removed session's draft", async () => {
  const { api } = await renderChat("s-wait", { wired: true });
  let fail!: (error: Error) => void;
  const send = vi.spyOn(api, "sessionSend").mockReturnValueOnce(new Promise((_, reject) => { fail = reject; }));
  fireEvent.change(box(), { target: { value: "removed draft" } });
  fireEvent.keyDown(box(), { key: "Enter" });
  expect(send).toHaveBeenCalledTimes(1);

  await act(async () => {
    api.emit("session-removed", { id: "s-wait" });
    fail(new Error("session removed"));
  });
  expect(useUnsent.getState().bySession["s-wait"]).toBeUndefined();
});

// S-CH-5
test("send_becomes_stop_when_working_and_empty", async () => {
  const { api, user } = await renderChat("s-run");
  const stop = screen.getByRole("button", { name: "Dừng agent (Esc)" });
  expect(stop).toHaveClass("stop");
  await user.click(stop);
  expect(api.calls.at(-1)?.name).toBe("sessionStop");
  await user.type(box(), "x");
  expect(screen.getByRole("button", { name: "Gửi" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Dừng agent (Esc)" })).toBeNull();
});

// S-CH-5
test("Stop is also there while the agent waits for a permission, and not while it waits for you", async () => {
  const perm = await renderChat("s-perm");
  expect(screen.getByRole("button", { name: "Dừng agent (Esc)" })).toBeInTheDocument();
  perm.unmount();
  await renderChat("s-wait");
  expect(screen.queryByRole("button", { name: "Dừng agent (Esc)" })).toBeNull();
});

// S-CH-5: a held Esc (key repeat) that began in another control, e.g. the team budget editor it just closed, is not a
// request to stop the agent.
test("held_escape_repeat_does_not_stop_the_agent", async () => {
  const { api } = await renderChat("s-run");
  fireEvent.keyDown(document.body, { key: "Escape", repeat: true });
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
});

// S-CH-5
test("esc_stops_running_agent", async () => {
  const { api, user } = await renderChat("s-run");
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop" && c.args[0] === "s-run")).toBe(true);
});

// S-SB-11
test("a remapped stop shortcut works while sidebar sessions are selected", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-run", { api });
  const settings = await api.settingsGet();
  settings.shortcuts.bindings.escape = ["Ctrl+J"];
  act(() => {
    useSettings.getState().set(settings);
    useUi.getState().toggleSelected("s-wait");
  });
  await user.keyboard("{Control>}j{/Control}");
  expect(api.calls.filter(c => c.name === "sessionStop")).toEqual([{ name: "sessionStop", args: ["s-run"] }]);
});

test("esc stops it from inside the empty box too, and not a session that runs no turn", async () => {
  const run = await renderChat("s-run");
  await run.user.click(box());
  await run.user.keyboard("{Escape}");
  expect(run.api.calls.filter(c => c.name === "sessionStop")).toHaveLength(1);
  run.unmount();
  const wait = await renderChat("s-wait");
  await wait.user.keyboard("{Escape}");
  expect(wait.api.calls.some(c => c.name === "sessionStop")).toBe(false);
});

test("esc does nothing when a dialog is open or the composer has text", async () => {
  const { api, user } = await renderChat("s-run");
  act(() => useOverlayStore.getState().openOverlay("x"));
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
  act(() => useOverlayStore.getState().closeOverlay("x"));
  await user.type(box(), "a");
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
  await user.clear(box());
  await user.keyboard("{Escape}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionStop", args: ["s-run"] });
});

test("attachments add, show and remove", async () => {
  const { api, user } = await renderChat("s-wait");
  api.nextPickedFiles = ["C:\\w\\a.png"];
  await user.click(screen.getByRole("button", { name: "Đính kèm tệp" }));
  expect(await screen.findByText("a.png")).toBeInTheDocument();
  act(() => api.dropFiles(["C:\\w\\b.md", "C:\\w\\a.png"])); // a file already attached is not added twice
  expect(screen.getByText("b.md")).toBeInTheDocument();
  expect(screen.getAllByText("a.png")).toHaveLength(1);
  await user.click(screen.getByRole("button", { name: "Bỏ a.png" }));
  expect(screen.queryByText("a.png")).toBeNull();
  await user.click(box());
  await user.keyboard("{Enter}"); // the file alone is a message
  expect(api.calls.at(-1)).toEqual({ name: "sessionSend", args: ["s-wait", "", ["C:\\w\\b.md"], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
  expect(screen.queryByText("b.md")).toBeNull(); // the chips clear with the box
});

test("picking nothing (the dialog was cancelled) attaches nothing", async () => {
  const { api, user } = await renderChat("s-wait");
  api.nextPickedFiles = [];
  await user.click(screen.getByRole("button", { name: "Đính kèm tệp" }));
  expect(document.querySelector(".fchip")).toBeNull();
});

// S-CH-6
test("queue card steer now, edit, delete, clear all", async () => {
  const api = new FakeApi();
  for (const text of ["one", "two", "three", "four"]) await api.sessionSend("s-run", text, text === "two" ? ["C:\\w\\q.md"] : [], false);
  const [one, two, three] = (await api.sessionQueueList("s-run")).map(m => m.id);
  const { user } = await renderChat("s-run", { api, wired: true });
  expect(await screen.findByText("4 tin nhắn đang chờ, gửi khi agent xong lượt")).toBeInTheDocument();
  const cards = () => [...document.querySelectorAll(".qc .qt")].map(e => e.textContent);
  const card = (text: string) => screen.getByText(text, { selector: ".qt" }).closest(".qc") as HTMLElement;

  await user.click(within(card("one")).getByRole("button", { name: "Chen ngay" }));
  expect(lastCall(api)).toEqual({ name: "sessionQueueSendNow", args: ["s-run", one] });
  expect(cards()).toEqual(["two", "three", "four"]); // the message itself is in the transcript now

  await user.click(within(card("two")).getByRole("button", { name: "Sửa" }));
  expect(lastCall(api)).toEqual({ name: "sessionQueueRemove", args: ["s-run", two] });
  expect(box()).toHaveValue("two");
  expect(screen.getByText("q.md")).toBeInTheDocument(); // what was attached comes back with the text
  expect(cards()).toEqual(["three", "four"]);

  await user.click(within(card("three")).getByRole("button", { name: "Xoá" }));
  expect(lastCall(api)).toEqual({ name: "sessionQueueRemove", args: ["s-run", three] });
  expect(cards()).toEqual(["four"]);

  await user.click(screen.getByRole("button", { name: "Xoá hết" }));
  expect(lastCall(api)).toEqual({ name: "sessionQueueClear", args: ["s-run"] });
  expect(cards()).toEqual([]);
  expect(screen.queryByText(/tin nhắn đang chờ/)).toBeNull();
});

// S-CH-6
test("Edit puts the queued text after what is already in the box instead of replacing it", async () => {
  const api = new FakeApi();
  await api.sessionSend("s-run", "queued", [], false);
  const { user } = await renderChat("s-run", { api });
  await user.type(box(), "my draft");
  await user.click(await screen.findByRole("button", { name: "Sửa" }));
  expect(box()).toHaveValue("my draft\nqueued");
  expect(box()).toHaveFocus();
});

test("the cards follow queue-changed, and a message the agent sent from the queue goes from them", async () => {
  const { api } = await renderChat("s-run", { wired: true });
  expect(screen.queryByText(/tin nhắn đang chờ/)).toBeNull();
  await act(async () => {
    await api.sessionSend("s-run", "first", [], false);
    await api.sessionSend("s-run", "second", [], false);
  });
  expect(screen.getByText("2 tin nhắn đang chờ, gửi khi agent xong lượt")).toBeInTheDocument();
  act(() => api.emit("queue-changed", { session_id: "s-run", items: [] })); // the agent finished its turn and took them
  expect(screen.queryByText(/tin nhắn đang chờ/)).toBeNull();
  act(() => api.emit("queue-changed", { session_id: "s-wait", items: [{ id: "q", session_id: "s-wait", position: 0, text: "other session", attachments: [] }] }));
  expect(screen.queryByText("other session")).toBeNull(); // another session's queue is not this one's
});

// S-CH-8
test("hint line per state", async () => {
  const run = await renderChat("s-run");
  expect(document.querySelector(".composer > .cstate")).toBeNull();
  fireEvent.change(box(), { target: { value: "draft" } });
  expect(screen.getByText("Enter xếp hàng · Ctrl+Enter chen vào lượt · Esc để dừng")).toBeInTheDocument();
  run.unmount();
  const perm = await renderChat("s-perm");
  expect(screen.getByText("Trả lời yêu cầu ở trên")).toBeInTheDocument();
  perm.unmount();
  const wait = await renderChat("s-wait");
  expect(document.querySelector(".cstate")).toBeNull();
  wait.unmount();
  // an error says what it was, in the language of the interface
  const api = new FakeApi();
  const err = await renderChat("s-a2", { api });
  await act(() => useTranscript.getState().fetch(api, "s-a2"));
  expect(screen.getByText("Agent gặp lỗi · Gửi tin nhắn để thử lại")).toBeInTheDocument();
  err.unmount();
});

test("an error that is a notice key is translated in the hint", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-a2"] = [{ seq: 1, at: "t", event: { type: "error", message: "notice.cli_missing" } }];
  await renderChat("s-a2", { api });
  await act(() => useTranscript.getState().fetch(api, "s-a2"));
  expect(screen.getByText(/Không tìm thấy CLI của agent.* · Gửi tin nhắn để thử lại/)).toBeInTheDocument();
});

test("header shows sleep or wake by state", async () => {
  const run = await renderChat("s-run");
  await run.user.click(screen.getByRole("button", { name: "Cho ngủ" }));
  await run.user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Dừng và cho ngủ" }));
  expect(run.api.calls.at(-1)).toEqual({ name: "sessionSleep", args: ["s-run"] });
  expect(await screen.findByRole("button", { name: "Đánh thức" })).toBeInTheDocument(); // the answer moved the session to sleeping
  await run.user.click(screen.getByRole("button", { name: "Đánh thức" }));
  expect(run.api.calls.at(-1)).toEqual({ name: "sessionWake", args: ["s-run"] });
  run.unmount();
  const sleep = await renderChat("s-sleep");
  expect(screen.queryByRole("button", { name: "Cho ngủ" })).toBeNull();
  await sleep.user.click(screen.getByRole("button", { name: "Đánh thức" }));
  expect(sleep.api.calls.filter(call => call.name === "sessionWake")).toEqual([{ name: "sessionWake", args: ["s-sleep"] }]);
});

test("sleep while working or waiting; wake sleeping sessions, restart exited or failed sessions; neither in between", async () => {
  const offered = async (id: string) => {
    const { unmount } = await renderChat(id);
    const found = [screen.queryByRole("button", { name: "Cho ngủ" }) ? "sleep" : "", screen.queryByRole("button", { name: "Đánh thức" }) ? "wake" : "", screen.queryByRole("button", { name: "Khởi động lại" }) ? "restart" : ""].filter(Boolean);
    unmount();
    return found;
  };
  expect(await offered("s-run")).toEqual(["sleep"]); // working
  expect(await offered("s-wait")).toEqual(["sleep"]); // waiting_input
  expect(await offered("s-perm")).toEqual(["sleep"]); // needs_permission
  expect(await offered("s-sleep")).toEqual(["wake"]); // sleeping
  expect(await offered("s-exit")).toEqual(["restart"]); // exited
  expect(await offered("s-a2")).toEqual(["restart"]); // error
  expect(await offered("s-start")).toEqual([]); // starting
  expect(await offered("s-a3")).toEqual([]); // done
});

test("a failed sleep says why and leaves the header as it was", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-run", { api });
  api.failNext("sessionSleep", "session service is closed");
  await user.click(screen.getByRole("button", { name: "Cho ngủ" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Dừng và cho ngủ" }));
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "session service is closed" });
  expect(screen.getByRole("button", { name: "Cho ngủ" })).toBeInTheDocument();
});

test("a terminal session, and a blank one, have no message box: the agent is not a chat agent", async () => {
  const terminal = await renderChat("s-sleep"); // terminal, codex
  expect(screen.queryByRole("textbox")).toBeNull();
  terminal.unmount();
  const blank = await renderChat("s-exit"); // blank terminal
  expect(screen.queryByRole("textbox")).toBeNull();
  blank.unmount();
  await renderChat("s-wait");
  expect(box()).toBeInTheDocument();
});

test("what is typed stays when a diff takes the main area and the chat comes back, and belongs to its session", async () => {
  const { api, user, rerender } = await renderChat("s-wait");
  api.seed.gitStatusBySession["s-wait"] = { branch: "x", upstream: null, ahead: 0, behind: 0, files: [{ path: "b.txt", index: ".", worktree: "M", renamed_from: null }] };
  await user.type(box(), "half a thought");
  act(() => useUi.getState().openViewer({ kind: "diff", sessionId: "s-wait", group: "changes", path: "b.txt" }));
  expect(screen.queryByRole("textbox", { name: /nhắn/i })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Quay lại chat" }));
  expect(box()).toHaveValue("half a thought");
  rerender(<ChatView sessionId="s-run" />);
  expect(box()).toHaveValue("");
  rerender(<ChatView sessionId="s-wait" />);
  expect(box()).toHaveValue("half a thought");
});

test("opening another session replaces the transcript and the box, it does not add to them", async () => {
  const error = vi.spyOn(console, "error").mockImplementation(() => {}); // React says so when two siblings share a key
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => useSessions.getState().load(api));
  await act(async () => useUi.getState().openSession("s-run"));
  await act(async () => useUi.getState().openSession("s-a2"));
  expect(document.querySelectorAll(".tr-list")).toHaveLength(1);
  expect(document.querySelectorAll(".compose")).toHaveLength(1);
  expect(screen.getByText("API Error: Connection error.")).toHaveAttribute("translate", "no");
  expect(screen.queryByText(/Truy vấn quét cả bảng/)).toBeNull();
  expect(error).not.toHaveBeenCalled();
  error.mockRestore();
});
