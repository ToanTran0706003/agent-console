import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, onTestFinished, vi } from "vitest";
import type { AskQuestion } from "../bindings/AskQuestion";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { previewFake } from "../ipc/preview";
import { useTranscript } from "../state/transcript";
import { flushDrafts } from "../state/unsent";
import { renderWithApi } from "../test/render";
import App from "./App";
import { Handoff } from "./Handoff";
import css from "./Chat.css?raw";
it("caps the user bubble at eighty percent of the lane", () => {
  expect(css).toMatch(/\.chat \.tr-row\.mine \.bub \{[^}]*max-width: 80%/);
});

it("composer_controls_overflow_when_narrow", async () => {
  const api = previewFake("composer-menu");
  const originalRect = HTMLElement.prototype.getBoundingClientRect;
  const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.matches(".ctools")) return new DOMRect(0, 0, 300 - 30, 40);
    const button = this.querySelector(":scope > button, :scope > .tooltip-trigger > button");
    if (button?.matches(".cchip-model")) return new DOMRect(0, 0, 104, 28);
    if (button?.matches(".composer-context-ring")) return new DOMRect(0, 0, 100, 28);
    if (button) return new DOMRect(0, 0, 28, 28);
    return originalRect.call(this);
  });
  try {
    const { user } = await openChat(api);
    const attach = await screen.findByRole("button", { name: "Attach files" });
    const mode = screen.getByRole("button", { name: /^Permission mode:/i });
    const more = screen.getByRole("button", { name: "More chat controls" });
    expect(screen.queryByRole("button", { name: /context: 27%/i })).toBeNull();
    attach.focus();
    await user.tab();
    expect(mode).toHaveFocus();
    await user.tab();
    expect(more).toHaveFocus();
    await user.keyboard("{Enter}");
    const context = screen.getByRole("button", { name: /context: 27%/i });
    expect(context).toHaveFocus();
    const model = screen.getByRole("button", { name: /^Model:/i });
    expect(model).toBeVisible();
    await user.keyboard("{Escape}");
    expect(more).toHaveFocus();
    expect(screen.queryByRole("button", { name: /context: 27%/i })).toBeNull();
    await user.tab();
    expect(model).toHaveFocus();
  } finally {
    rect.mockRestore();
  }
});

async function openChat(api = previewFake("workspaces")) {
  api.seed.settings.language = "en";
  api.seed.sessions.find(s => s.id === "s-wait")!.host_id = "local";
  await api.tabsOpen({ kind: "session", session_id: "s-wait", target: null });
  const view = renderWithApi(<App />, api);
  await screen.findAllByRole("tab");
  return view;
}

function railPrompt(seq: number, text: string): TranscriptItem {
  return { seq, at: new Date().toISOString(), event: { type: "user_message", text, attachments: [], steered: false } };
}

it("recall_only_at_empty_visual_edge", async () => {
  const api = previewFake("workspaces");
  api.seed.transcripts["s-wait"] = [railPrompt(1, "Earlier prompt"), railPrompt(2, "Latest prompt")];
  const other = api.seed.sessions.find(s => s.id === "s-perm")!;
  other.host_id = "local";
  api.seed.transcripts[other.id] = [railPrompt(1, "Other session prompt")];
  const { user } = await openChat(api);
  const box = await screen.findByRole<HTMLTextAreaElement>("textbox", { name: /Message/ });
  await screen.findByText("Latest prompt");
  await user.click(box);

  for (const modifier of ["ctrlKey", "metaKey", "altKey", "shiftKey"]) {
    expect(fireEvent.keyDown(box, { key: "ArrowUp", [modifier]: true })).toBe(true);
    expect(box).toHaveValue("");
  }
  fireEvent.compositionStart(box);
  expect(fireEvent.keyDown(box, { key: "ArrowUp" })).toBe(true);
  expect(box).toHaveValue("");
  fireEvent.compositionEnd(box);
  vi.spyOn(api, "pickFiles").mockResolvedValueOnce(["C:/demo/notes.txt"]);
  await user.click(screen.getByRole("button", { name: "Attach files" }));
  const remove = await screen.findByRole("button", { name: "Remove notes.txt" });
  await user.click(box);
  expect(fireEvent.keyDown(box, { key: "ArrowUp" })).toBe(true);
  expect(box).toHaveValue("");
  await user.click(remove);
  await user.click(box);

  await user.keyboard("{ArrowUp}");
  expect(box).toHaveValue("Latest prompt");
  box.setSelectionRange(3, 6);
  expect(fireEvent.keyDown(box, { key: "ArrowUp" })).toBe(true);
  expect(box).toHaveValue("Latest prompt");
  box.setSelectionRange(0, 0);
  await user.keyboard("{ArrowUp}");
  expect(box).toHaveValue("Earlier prompt");
  await user.keyboard("{ArrowDown}");
  expect(box).toHaveValue("Latest prompt");
  await user.keyboard("{ArrowDown}");
  expect(box).toHaveValue("");

  await user.keyboard("{ArrowUp}");
  await user.type(box, " edited");
  expect(fireEvent.keyDown(box, { key: "ArrowDown" })).toBe(true);
  expect(box).toHaveValue("Latest prompt edited");
  fireEvent.change(box, { target: { value: "First line\nSecond line" } });
  expect(fireEvent.keyDown(box, { key: "ArrowUp" })).toBe(true);
  expect(box).toHaveValue("First line\nSecond line");

  fireEvent.change(box, { target: { value: "@" } });
  fireEvent.select(box);
  expect(screen.getByRole("listbox")).toBeVisible();
  await user.keyboard("{ArrowUp}{ArrowDown}");
  expect(box).toHaveValue("@");

  await user.click(screen.getByRole("button", { name: other.title }));
  await screen.findByText("Other session prompt");
  const otherBox = await screen.findByRole("textbox", { name: /Message/ });
  await user.click(otherBox);
  await user.keyboard("{ArrowUp}{ArrowUp}");
  expect(otherBox).toHaveValue("Other session prompt");
  expect(api.calls.some(c => c.name === "sessionSend" || c.name === "sessionQueueSendNow")).toBe(false);
});

it("uses native arrow movement inside recalled multiline text", async () => {
  const api = previewFake("workspaces");
  const latest = "First line\nLast line";
  api.seed.transcripts["s-wait"] = [railPrompt(1, "Earlier prompt"), railPrompt(2, latest)];
  const { user } = await openChat(api);
  await screen.findByRole("button", { name: /First line/ });
  const box = await screen.findByRole<HTMLTextAreaElement>("textbox", { name: /Message/ });
  await user.click(box);
  await user.keyboard("{ArrowUp}");
  expect(box).toHaveValue(latest);
  expect(fireEvent.keyDown(box, { key: "ArrowUp" })).toBe(true);
  expect(box).toHaveValue(latest);
  box.setSelectionRange(0, 0);
  expect(fireEvent.keyDown(box, { key: "ArrowDown" })).toBe(true);
  expect(box).toHaveValue(latest);
  await user.keyboard("{ArrowUp}");
  expect(box).toHaveValue("Earlier prompt");
});

it("rail_jump_survives_prepend", async () => {
  const api = previewFake("workspaces");
  api.seed.transcripts["s-wait"] = [railPrompt(1, "Earlier prompt"), railPrompt(2, "Target prompt"), railPrompt(3, "Latest prompt")];
  const open = api.sessionOpen.bind(api);
  vi.spyOn(api, "sessionOpen").mockImplementation(id => open(id, 2));
  const pages = vi.spyOn(api, "sessionTranscriptPage");
  const { user } = await openChat(api);
  const rail = await screen.findByRole("toolbar", { name: "Your messages" });
  const target = within(rail).getByRole("button", { name: /Target prompt/ });
  await user.hover(target);
  expect(screen.getByRole("tooltip")).toHaveTextContent("Target prompt");
  await user.unhover(target);
  expect(screen.queryByRole("tooltip")).toBeNull();
  act(() => target.focus());
  expect(screen.getByRole("tooltip")).toHaveTextContent("Target prompt");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(target).toHaveFocus();

  await user.click(screen.getByRole("button", { name: /earlier messages/i }));
  await within(rail).findByRole("button", { name: /Earlier prompt/ });
  expect(within(rail).getByRole("button", { name: /Target prompt/ })).toBe(target);
  const list = screen.getByTestId("transcript-list");
  const targetRow = within(list).getByText("Target prompt").closest<HTMLElement>("[data-transcript-row]")!;
  const latestRow = within(list).getByText("Latest prompt").closest<HTMLElement>("[data-transcript-row]")!;
  vi.spyOn(targetRow, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 120, 100, 20));
  vi.spyOn(latestRow, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 300, 100, 20));
  vi.spyOn(list, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 20, 100, 100));
  Object.defineProperties(list, { clientHeight: { value: 100 }, scrollHeight: { value: 700 } });
  list.scrollTop = 70;
  const fetches = pages.mock.calls.length;
  act(() => target.focus());
  await user.keyboard("{Enter}");
  expect(targetRow).toHaveAttribute("data-transcript-row", "2");
  expect(list.scrollTop).toBe(170);
  expect(pages).toHaveBeenCalledTimes(fetches);
  expect(screen.queryByRole("tooltip")).toBeNull();
});

it("walks sampled prompts, reconciles a removed target, and clears the preview on session change", async () => {
  const api = previewFake("workspaces");
  api.seed.transcripts["s-wait"] = Array.from({ length: 38 }, (_, i) => railPrompt(i + 1, `Prompt ${i + 1}.`));
  const { user } = await openChat(api);
  const rail = within(await screen.findByRole("toolbar", { name: "Your messages" }));
  const first = rail.getByRole("button", { name: /Prompt 1\./ });
  expect(rail.getAllByRole("button").length).toBeLessThanOrEqual(20);
  expect(rail.queryByRole("button", { name: /Prompt 2\./ })).toBeNull();
  act(() => first.focus());
  await user.keyboard("{ArrowDown}");
  expect(rail.getByRole("button", { name: /Prompt 2\./ })).toHaveFocus();
  expect(screen.getByRole("tooltip")).toHaveTextContent("Prompt 2.");

  const list = screen.getByTestId("transcript-list");
  Object.defineProperties(list, { clientHeight: { value: 100 }, scrollHeight: { value: 700 } });
  list.scrollTop = 80;
  fireEvent.scroll(list);
  act(() => useTranscript.setState(state => ({
    bySession: { ...state.bySession, "s-wait": state.bySession["s-wait"]!.slice(2) },
    lineage: { ...state.lineage, "s-wait": {} },
  })));
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(list.scrollTop).toBe(80);
  expect(rail.getByRole("button", { name: /Prompt 3\./ })).toHaveAttribute("tabindex", "0");

  act(() => rail.getByRole("button", { name: /Prompt 3\./ }).focus());
  await user.keyboard("{End}");
  expect(screen.getByRole("tooltip")).toHaveTextContent("Prompt 38.");
  await user.keyboard("{Home}");
  expect(rail.getByRole("button", { name: /Prompt 3\./ })).toHaveFocus();
  await user.click(screen.getByRole("button", { name: api.seed.sessions.find(s => s.id === "s-perm")!.title }));
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(screen.queryByRole("button", { name: /Prompt 3\./ })).toBeNull();
});

it("keeps the unseen marker and lets the reader jump to the latest message after using the rail", async () => {
  const api = previewFake("workspaces");
  api.seed.sessions.find(session => session.id === "s-wait")!.last_seen_seq = 1;
  api.seed.transcripts["s-wait"] = [railPrompt(1, "Read prompt"), railPrompt(2, "Unseen prompt")];
  const { user } = await openChat(api);
  const rail = within(await screen.findByRole("toolbar", { name: "Your messages" }));
  const list = screen.getByTestId("transcript-list");
  Object.defineProperties(list, { clientHeight: { value: 100 }, scrollHeight: { value: 700 } });
  list.scrollTop = 80;
  fireEvent.scroll(list);
  await user.click(rail.getByRole("button", { name: /Read prompt/ }));
  expect(within(list).getByRole("separator", { name: "New" })).toBeVisible();

  appendInChat(api, railPrompt(3, "Incoming prompt"));
  expect(list.scrollTop).toBe(80);
  await user.click(screen.getByRole("button", { name: "1 new message" }));
  expect(list.scrollTop).toBe(600);
  expect(list).toHaveFocus();
});

function appendInChat(api: Awaited<ReturnType<typeof openChat>>["api"], item: TranscriptItem) {
  api.seed.transcripts["s-wait"]!.push(item);
  act(() => api.emit("transcript-appended", { session_id: "s-wait", item }));
}

function askInChat(api: Awaited<ReturnType<typeof openChat>>["api"], seq = 100, question = "Which branch?", options: AskQuestion["options"] = []) {
  const item: TranscriptItem = {
    seq, at: new Date().toISOString(),
    event: {
      type: "question_asked", request_id: `question-${seq}`, deadline: new Date(Date.now() + 60_000).toISOString(),
      questions: [{ header: "", question, options, multi_select: options.length > 0, allow_other: true, secret: false }],
    },
  };
  appendInChat(api, item);
}

it("uses collapsible request headers and keeps fields and actions in dock and history", async () => {
  const { user, api } = await openChat();
  await screen.findByRole("textbox", { name: /Message/ });
  askInChat(api, 100, "Which branch?", [{ label: "Release", description: "Last stable build" }]);
  appendInChat(api, {
    seq: 101, at: new Date().toISOString(),
    event: {
      type: "permission_requested", request_id: "new-permission", deadline: new Date(Date.now() + 60_000).toISOString(),
      tool: "Bash", input: { command: "git status" }, reason: "Review the working tree",
    },
  });
  const history = within(screen.getByRole("log", { name: "Chat" }));
  expect(history.getByRole("heading", { name: "Which branch?" })).toBeVisible();
  expect(history.getByRole("button", { name: /^Release/ })).toBeVisible();
  await user.click(history.getByRole("button", { name: "Collapse request in history" }));
  expect(history.queryByRole("button", { name: "Skip" })).toBeNull();
  await user.click(history.getByRole("button", { name: "Expand request in history" }));
  expect(history.getByRole("button", { name: "Skip" })).toBeVisible();
  const dockToggle = screen.getByRole("button", { name: "Collapse request" });
  expect(dockToggle.closest("header")).toContainElement(screen.getByRole("heading", { name: /wants to run/i }));
  expect(screen.getByText("git status")).toBeVisible();
  expect(screen.getByRole("textbox", { name: /Reason \(optional\)/ })).toBeVisible();
  expect(screen.getByRole("button", { name: /^Allow A/ })).toBeVisible();
});

it("ignores composing and repeated activation keys on a question decision", async () => {
  const { user, api } = await openChat();
  await screen.findByRole("textbox", { name: /Message/ });
  askInChat(api);
  const response = await screen.findByRole("textbox", { name: "Your answer" });
  await user.type(response, "bản nháp");
  const answer = screen.getByRole("button", { name: "Answer" });
  const send = vi.spyOn(api, "sessionAnswerQuestion").mockResolvedValue(undefined);
  const activate = (event: KeyboardEventInit) => {
    if (fireEvent.keyDown(answer, { key: "Enter", ...event })) fireEvent.click(answer);
  };
  answer.focus();
  activate({ isComposing: true });
  expect(send).not.toHaveBeenCalled();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(answer).toBeEnabled());
  activate({ repeat: true });
  expect(send).toHaveBeenCalledExactlyOnceWith("s-wait", "question-100", [["bản nháp"]]);
});

it("collapse_request_preserves_both_drafts", async () => {
  const { user, api } = await openChat();
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await user.type(box, "message draft");
  vi.spyOn(api, "pickFiles").mockResolvedValueOnce(["C:/demo/request-notes.txt"]);
  await user.click(screen.getByRole("button", { name: "Attach files" }));
  const attachment = await screen.findByRole("button", { name: "Remove request-notes.txt" });
  askInChat(api);
  const answer = await screen.findByRole("textbox", { name: "Your answer" });
  await user.type(answer, "answer draft");
  await user.click(screen.getByRole("button", { name: "Collapse request" }));

  expect(screen.queryByRole("textbox", { name: "Your answer" })).toBeNull();
  expect(box).toHaveFocus();
  expect(box).toHaveValue("message draft");
  expect(attachment).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Expand request" }));

  expect(screen.queryByRole("textbox", { name: /Message/ })).toBeNull();
  expect(screen.queryByRole("button", { name: "Remove request-notes.txt" })).toBeNull();
  expect(screen.getByRole("group", { name: /has a question/ })).toHaveFocus();
  expect(screen.getByRole("textbox", { name: "Your answer" })).toHaveValue("answer draft");
  expect(box).toHaveValue("message draft");
  expect(api.calls.filter(c => c.name === "sessionSend" || c.name === "sessionAnswerQuestion")).toEqual([]);
});

it("leaves an IME composition in the composer when a request arrives", async () => {
  const { user, api } = await openChat();
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await user.click(box);
  fireEvent.compositionStart(box);
  askInChat(api);
  expect(await screen.findByRole("button", { name: "Expand request" })).toBeVisible();
  expect(box).toHaveFocus();
  fireEvent.keyDown(box, { key: "Enter", isComposing: true });
  fireEvent.compositionEnd(box);
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
});

it("keeps older requests answerable in the transcript until they move into the dock", async () => {
  const { user, api } = await openChat();
  await screen.findByRole("textbox", { name: /Message/ });
  askInChat(api);
  askInChat(api, 101, "Where should it go?");

  const transcript = within(screen.getByRole("log", { name: "Chat" }));
  const dock = within(screen.getByRole("button", { name: "Collapse request" }).closest(".chat-request-dock")!);
  expect(dock.getByText("Where should it go?")).toBeVisible();
  expect(transcript.queryByText("Where should it go?")).toBeNull();
  expect(transcript.getByText("Which branch?")).toBeVisible();
  await user.type(transcript.getByRole("textbox", { name: "Your answer" }), "release");
  expect(transcript.getByRole("button", { name: "Answer" })).toBeEnabled();

  await user.type(dock.getByRole("textbox", { name: "Your answer" }), "staging");
  await user.click(dock.getByRole("button", { name: "Answer" }));
  expect(await dock.findByText("Which branch?")).toBeVisible();
  expect(transcript.queryByText("Which branch?")).toBeNull();
  expect(api.calls.filter(c => c.name === "sessionAnswerQuestion")).toEqual([
    { name: "sessionAnswerQuestion", args: ["s-wait", "question-101", [["staging"]]] },
  ]);
});

it("retains a question draft and caret when a newer request moves it to the transcript", async () => {
  const { user, api } = await openChat();
  await screen.findByRole("textbox", { name: /Message/ });
  askInChat(api, 100, "Which branch?", [{ label: "Release", description: "" }]);
  await user.click(screen.getByRole("button", { name: "Release" }));
  await user.click(screen.getByRole("button", { name: "Other…" }));
  const answer = screen.getByRole<HTMLInputElement>("textbox", { name: "Your answer" });
  await user.type(answer, "bản nháp");
  answer.setSelectionRange(4, 6, "backward");

  askInChat(api, 101, "Where should it go?");
  const transcript = within(screen.getByRole("log", { name: "Chat" }));
  const moved = transcript.getByRole<HTMLInputElement>("textbox", { name: "Your answer" });
  expect(moved).toHaveValue("bản nháp");
  expect(transcript.getByRole("button", { name: "Other…" })).toHaveAttribute("aria-pressed", "true");
  expect(transcript.getByRole("button", { name: "Release" })).toHaveAttribute("aria-pressed", "true");
  expect(moved).toHaveFocus();
  expect([moved.selectionStart, moved.selectionEnd, moved.selectionDirection]).toEqual([4, 6, "backward"]);
});

it("retains a deny reason and caret when the older request moves to the dock", async () => {
  const { user, api } = await openChat();
  await screen.findByRole("textbox", { name: /Message/ });
  appendInChat(api, {
    seq: 100, at: new Date().toISOString(),
    event: {
      type: "permission_requested", request_id: "older-permission", deadline: new Date(Date.now() + 60_000).toISOString(),
      tool: "Bash", input: { command: "git status" }, reason: null,
    },
  });
  askInChat(api, 101);
  const transcript = within(screen.getByRole("log", { name: "Chat" }));
  const reason = transcript.getByRole<HTMLInputElement>("textbox", { name: /Reason \(optional\)/ });
  await user.type(reason, "needs review");
  reason.setSelectionRange(5, 5);
  await user.click(screen.getByRole("button", { name: "Skip" }));

  const dock = within(screen.getByRole("button", { name: "Collapse request" }).closest(".chat-request-dock")!);
  const moved = await dock.findByRole<HTMLInputElement>("textbox", { name: /Reason \(optional\)/ });
  expect(moved).toHaveValue("needs review");
  expect([moved.selectionStart, moved.selectionEnd]).toEqual([5, 5]);
});

it("keeps a rejected answer, resets the dock for a newer request, and returns focus after completion", async () => {
  const { user, api } = await openChat();
  const box = await screen.findByRole("textbox", { name: /Message/ });
  askInChat(api);
  const answer = await screen.findByRole("textbox", { name: "Your answer" });
  await user.type(answer, "draft answer");
  const submit = screen.getByRole("button", { name: "Answer" });
  const send = vi.spyOn(api, "sessionAnswerQuestion").mockRejectedValueOnce(new Error("[io] Answer rejected"));
  await user.click(submit);
  expect(send).toHaveBeenCalledExactlyOnceWith("s-wait", "question-100", [["draft answer"]]);
  await waitFor(() => expect(submit).toBeEnabled());
  expect(answer).toHaveValue("draft answer");

  await user.click(screen.getByRole("button", { name: "Collapse request" }));
  askInChat(api, 101, "Where should it go?");
  const dock = within(screen.getByRole("button", { name: "Collapse request" }).closest(".chat-request-dock")!);
  expect(await dock.findByText("Where should it go?")).toBeVisible();
  expect(dock.getByRole("textbox", { name: "Your answer" })).toHaveValue("");
  expect(screen.queryByRole("button", { name: "Expand request" })).toBeNull();
  await user.click(dock.getByRole("button", { name: "Skip" }));
  await waitFor(() => expect(send).toHaveBeenLastCalledWith("s-wait", "question-101", null));
  // The previously unanswered question takes the dock once the newer one is complete.
  expect(await screen.findByRole("textbox", { name: "Your answer" })).toHaveValue("draft answer");
  await user.click(screen.getByRole("button", { name: "Answer" }));
  await waitFor(() => expect(box).toHaveFocus());
});

it("preserves drafts by tab and sends once after composition", async () => {
  const { user, api } = await openChat();
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await user.type(box, "draft");
  await user.click(screen.getByRole("button", { name: api.seed.sessions.find(s => s.id === "s-perm")!.title }));
  const collapse = await screen.findByRole("button", { name: "Collapse request" });
  await user.click(collapse);
  screen.getByRole("log").focus();
  await user.keyboard("ad");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  expect(await screen.findByRole("textbox", { name: /Message/ })).toHaveValue("");
  await user.click(screen.getByRole("tab", { name: /UAT-95/ }));
  const restored = await screen.findByDisplayValue("draft");
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  fireEvent.keyDown(restored, { key: "Enter", isComposing: true });
  expect(send).not.toHaveBeenCalled();
  fireEvent.keyDown(restored, { key: "Enter" });
  fireEvent.keyDown(restored, { key: "Enter" });
  expect(send).toHaveBeenCalledTimes(1);
  expect(send.mock.calls[0]?.slice(0, 2)).toEqual(["s-wait", "draft"]);
  const permissionSession = api.seed.sessions.find(s => s.id === "s-perm")!;
  await user.click(screen.getByRole("tab", { name: new RegExp(permissionSession.title) }));
  expect(await screen.findByRole("button", { name: "Collapse request" })).toBeVisible();
});

it("chat_stop_unknown_does_not_begin_duplicate", async () => {
  const api = previewFake("workspaces");
  const target = api.seed.sessions.find(s => s.id === "s-wait")!;
  target.state = "working";
  const other = api.seed.sessions.find(s => s.id === "s-perm")!;
  other.state = "waiting_input";
  api.seed.transcripts[other.id] = [];
  const queuedText = "Queued before Stop";
  expect(await api.sessionSend(target.id, queuedText, [], false)).toMatchObject({ type: "queued" });
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  const wake = vi.spyOn(api, "sessionWake");
  const resume = vi.spyOn(api, "sessionQueueResume");
  let rejectStop!: (error: Error) => void;
  const originalStop = api.sessionStop.bind(api);
  const stop = vi.spyOn(api, "sessionStop").mockImplementationOnce(async id => {
    expect(id).toBe(target.id);
    await originalStop(id);
    target.state = "disconnected";
    api.emit("session-changed", structuredClone(target));
    return new Promise((_, reject) => { rejectStop = reject; });
  });
  const first = await openChat(api);
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await first.user.click(screen.getByRole("button", { name: "Stop the agent (Esc)" }));
  expect(await screen.findByText("Could not confirm the turn stopped")).toBeVisible();
  expect(stop).toHaveBeenCalledTimes(1);
  await act(async () => rejectStop(new Error("transport lost")));
  expect(screen.getByText("Could not confirm the turn stopped")).toBeVisible();
  fireEvent.change(box, { target: { value: "Draft stays with UAT" } });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Resume" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Steer now" })).toBeDisabled();
  expect(box).toHaveValue("Draft stays with UAT");
  expect(await screen.findByText(queuedText)).toBeVisible();
  await first.user.click(screen.getByRole("button", { name: other.title }));
  const otherBox = await screen.findByRole("textbox", { name: /Message/ });
  fireEvent.change(otherBox, { target: { value: "Other owner's draft" } });
  await act(async () => { await flushDrafts(); });
  first.unmount();

  const reloaded = await openChat(api);
  const restored = await screen.findByDisplayValue("Draft stays with UAT");
  expect(within(restored.closest(".composer")!).getByText("Disconnected")).toBeVisible();
  expect(await screen.findByText(queuedText)).toBeVisible();
  expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
  await reloaded.user.click(screen.getByRole("button", { name: other.title }));
  expect(await screen.findByDisplayValue("Other owner's draft")).toBeVisible();
  await reloaded.user.click(screen.getByRole("tab", { name: /UAT-95/ }));
  const original = await screen.findByDisplayValue("Draft stays with UAT");
  expect(send).not.toHaveBeenCalled();
  expect(wake).not.toHaveBeenCalled();
  expect(resume).not.toHaveBeenCalled();
  // A new available session state is all today's API exposes. It does not auto-send either draft.
  target.state = "waiting_input";
  act(() => api.emit("session-changed", structuredClone(target)));
  expect(send).not.toHaveBeenCalled();
  expect(resume).not.toHaveBeenCalled();
  await reloaded.user.click(screen.getByRole("button", { name: "Resume" }));
  expect(resume).toHaveBeenCalledExactlyOnceWith(target.id);
  expect(await api.sessionQueueList(target.id)).toEqual([]);
  expect(original).toHaveValue("Draft stays with UAT");
  expect(send).not.toHaveBeenCalled();
  fireEvent.keyDown(original, { key: "Enter" });
  expect(send).toHaveBeenCalledTimes(1);
  expect(send.mock.calls[0]?.slice(0, 2)).toEqual([target.id, "Draft stays with UAT"]);
});

it.each(["waiting_input", "sleeping", "exited", "error", "done"] as const)("chat_stop_unknown_clears_when_session_settles (%s)", async state => {
  const api = previewFake("workspaces");
  const target = api.seed.sessions.find(s => s.id === "s-wait")!;
  target.state = "working";
  vi.spyOn(api, "sessionStop").mockRejectedValueOnce(new Error("Stop rejected"));
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  const { user } = await openChat(api);
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await user.click(screen.getByRole("button", { name: "Stop the agent (Esc)" }));
  const unknown = "Could not confirm the turn stopped";
  expect(await screen.findByText(unknown)).toBeVisible();
  fireEvent.change(box, { target: { value: "Preserved draft" } });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(send).not.toHaveBeenCalled();
  for (const unsettled of ["needs_permission", "disconnected"] as const) {
    target.state = unsettled;
    act(() => api.emit("session-changed", structuredClone(target)));
    expect(screen.getByText(unknown)).toBeVisible();
    fireEvent.keyDown(box, { key: "Enter" });
    expect(send).not.toHaveBeenCalled();
  }

  target.state = state;
  act(() => api.emit("session-changed", structuredClone(target)));
  expect(screen.queryByText(unknown)).not.toBeInTheDocument();
  expect(box).toHaveValue("Preserved draft");
  expect(screen.getByRole("button", { name: "Send" })).toBeEnabled();
  expect(send).not.toHaveBeenCalled();
  target.state = "working";
  act(() => api.emit("session-changed", structuredClone(target)));
  expect(screen.queryByText(unknown)).not.toBeInTheDocument();
  target.state = state;
  act(() => api.emit("session-changed", structuredClone(target)));
  fireEvent.keyDown(box, { key: "Enter" });
  expect(send).toHaveBeenCalledTimes(1);
  expect(send.mock.calls[0]?.slice(0, 2)).toEqual([target.id, "Preserved draft"]);
});

it("chat_stop_rejection_after_settled_status_keeps_draft_sendable", async () => {
  const api = previewFake("workspaces");
  const target = api.seed.sessions.find(s => s.id === "s-wait")!;
  target.state = "working";
  let rejectStop!: (error: Error) => void;
  vi.spyOn(api, "sessionStop").mockImplementationOnce(() => new Promise((_, reject) => { rejectStop = reject; }));
  const send = vi.spyOn(api, "sessionSend").mockReturnValue(new Promise(() => {}));
  const { user } = await openChat(api);
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await user.click(screen.getByRole("button", { name: "Stop the agent (Esc)" }));
  target.state = "waiting_input";
  act(() => api.emit("session-changed", structuredClone(target)));
  fireEvent.change(box, { target: { value: "Waiting for Stop reply" } });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(send).not.toHaveBeenCalled();
  await act(async () => rejectStop(new Error("Turn had already finished")));
  expect(screen.queryByText("Could not confirm the turn stopped")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Send" })).toBeEnabled();
  fireEvent.keyDown(box, { key: "Enter" });
  expect(send).toHaveBeenCalledTimes(1);
  expect(send.mock.calls[0]?.slice(0, 2)).toEqual([target.id, "Waiting for Stop reply"]);
});

it("keeps queued rows visible while the request owns the message box", async () => {
  const { api } = await openChat();
  const box = await screen.findByRole("textbox", { name: /Message/ });
  act(() => api.emit("queue-changed", { session_id: "s-wait", items: [
    { id: "held-1", session_id: "s-wait", position: 0, text: "Queued before the request", attachments: [] },
  ] }));
  askInChat(api);
  expect(await screen.findByText("Queued before the request")).toBeVisible();
  expect(box.closest(".compose")).toHaveAttribute("inert");
  expect(screen.queryByRole("textbox", { name: /Message/ })).toBeNull();
});

it("offers chat only to local providers and opens the created conversation", async () => {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  await api.hostSetRepoPath("ssh:build-box", "a-api", "/srv/api");
  await api.hostSetRepoPath("wsl:Ubuntu", "a-api", "/work/api");
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "New session" }));
  const form = within(screen.getByRole("dialog"));
  const machine = form.getByLabelText("Machine");
  const chat = () => form.queryByRole("radio", { name: "Chat" });
  await waitFor(() => expect(machine).toBeEnabled());
  await user.selectOptions(machine, "local");
  expect(chat()).toBeEnabled();
  for (const id of ["ssh:build-box", "wsl:Ubuntu", "local"]) {
    await user.selectOptions(machine, id);
    expect(machine).toHaveValue(id);
    if (id !== "local") expect(chat()).toBeNull();
  }
  await user.click(form.getByRole("radio", { name: "Plain terminal" }));
  expect(chat()).toBeNull();
  await user.click(form.getByRole("radio", { name: "Claude" }));
  await user.click(chat()!);
  await user.type(form.getByLabelText("Session name"), "Local chat");
  const create = form.getByRole("button", { name: "Create session" });
  await waitFor(() => expect(create).toBeEnabled());
  await user.click(create);
  await screen.findByRole("log", { name: "Chat" });
  expect(api.calls.find(c => c.name === "sessionCreate")?.args[0]).toMatchObject({ host_id: "local", mode: "chat" });
  expect(api.calls.some(c => c.name === "ptyOpen")).toBe(false);
});

it("labels the visible context percentage beside the model", async () => {
  const api = previewFake("composer-menu");
  api.seed.settings.language = "vi";
  await api.tabsOpen({ kind: "session", session_id: "s-wait", target: null });
  renderWithApi(<App />, api);
  expect(await screen.findByRole("button", { name: "Ngữ cảnh: 27%" })).toHaveTextContent("Ngữ cảnh: 27%");
});

const chatSessionRow = () => screen.getByRole("button", { name: "UAT-95 làm tròn tiền" });
function chatSessionMenu() {
  fireEvent.contextMenu(chatSessionRow());
  return within(screen.getByRole("menu"));
}

it("shows local agent and worktree details", async () => {
  const { api, user } = await openChat();
  const menu = chatSessionMenu();
  for (const name of ["Find in chat", "Compact context", "Switch agent"]) {
    expect(menu.getByRole("menuitem", { name }).querySelector("svg")).toBeInTheDocument();
  }
  await user.click(menu.getByRole("menuitem", { name: "Session details" }));
  const details = within(screen.getByRole("dialog", { name: "Session details" }));
  expect(details.getByText("Agent")).toBeVisible();
  expect(details.getByTitle(api.seed.sessions.find(s => s.id === "s-wait")!.worktree!.path)).toBeVisible();
  expect(details.getByText("Account")).toBeVisible();
  expect(details.getByRole("button", { name: "Copy path" })).toBeEnabled();
  expect(details.getByLabelText("Note")).toHaveValue("check totals");
});

it("finds in the current transcript and closes without stopping the session", async () => {
  const { user, api } = await openChat();
  await screen.findByRole("log");
  await user.keyboard("{Control>}f{/Control}");
  const find = screen.getByRole("searchbox", { name: "Find in chat" });
  await user.type(find, "KM-1108");
  expect(await screen.findByText("1/1")).toBeVisible();
  const rail = within(screen.getByRole("toolbar", { name: "Your messages" }));
  await user.hover(rail.getByRole("button", { name: /trường hợp có khuyến mại/ }));
  expect(screen.getByRole("tooltip")).toHaveTextContent("KM-1108");
  expect(screen.getByText("1/1")).toBeVisible();
  await user.keyboard("{Escape}");
  expect(find).not.toBeInTheDocument();
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
});

// S-CH-17
it("chat_reader_stays_put_and_find_walks_unloaded_anchor", async () => {
  const api = previewFake("workspaces");
  api.seed.transcripts["s-wait"] = [
    railPrompt(1, "Earlier invoice anchor"), railPrompt(2, "Visible prompt"), railPrompt(3, "Latest prompt"),
  ];
  const open = api.sessionOpen.bind(api);
  vi.spyOn(api, "sessionOpen").mockImplementation(id => open(id, 2));
  const pages = vi.spyOn(api, "sessionTranscriptPage");
  const { user } = await openChat(api);
  const list = screen.getByTestId("transcript-list");
  let height = 700;
  Object.defineProperties(list, { clientHeight: { value: 100 }, scrollHeight: { get: () => height } });
  list.scrollTop = 600;
  fireEvent.scroll(list);
  list.scrollTop = 595;
  fireEvent.scroll(list);
  height = 720;
  appendInChat(api, railPrompt(4, "Live update"));
  expect(list.scrollTop).toBe(595);
  expect(screen.queryByRole("button", { name: /Jump to latest|1 new message/ })).toBeNull();
  list.scrollTop = 540;
  fireEvent.scroll(list);
  expect(screen.getByRole("button", { name: /Jump to latest|1 new message/ })).toBeVisible();

  await user.keyboard("{Control>}f{/Control}");
  const find = screen.getByRole("searchbox", { name: "Find in chat" });
  await user.type(find, "invoice anchor");
  expect(screen.getByText("Loaded messages only")).toBeVisible();
  expect(screen.getByText("No results")).toBeVisible();
  expect(pages).not.toHaveBeenCalled();
  api.failNext("sessionTranscriptPage", "[io] History temporarily unavailable");
  await user.click(screen.getByRole("button", { name: "Load earlier history" }));
  const retry = within(await screen.findByRole("alert")).getByRole("button", { name: "Try again" });
  expect(find).toHaveValue("invoice anchor");
  await user.click(retry);
  expect(await screen.findByText("1/1")).toBeVisible();
  const target = screen.getByText("Earlier invoice anchor").closest("[data-transcript-row]");
  expect(target).toHaveAttribute("data-transcript-row", "1");
  expect(target).toHaveAttribute("data-find-active", "true");
  expect(pages.mock.calls.map(call => call.slice(0, 2))).toEqual([["s-wait", 2], ["s-wait", 2]]);
  await user.click(screen.getByRole("button", { name: "Close find" }));
  expect(list.scrollTop).toBe(540);
  await user.click(screen.getByRole("button", { name: /Jump to latest|1 new message/ }));
  expect(list.scrollTop).toBe(620);
});

it("chat_rewind_preview_cancel_keeps_files_and_history", async () => {
  const { api, user } = await openChat();
  const history = structuredClone(api.seed.transcripts["s-wait"]);
  const files = structuredClone(api.seed.filesBySession["s-wait"]);
  const callsBefore = api.calls.length;
  const menu = chatSessionMenu();
  expect(menu.queryByRole("menuitem", { name: /rewind|restore/i })).toBeNull();
  expect(screen.queryByRole("button", { name: /rewind|restore/i })).toBeNull();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog", { name: /rewind|restore/i })).toBeNull();
  expect(api.seed.transcripts["s-wait"]).toEqual(history);
  expect(api.seed.filesBySession["s-wait"]).toEqual(files);
  expect(api.calls.slice(callsBefore)).toEqual([]);
});

// S-CH-17
it("keeps a late history page out of a different session's find results", async () => {
  const api = previewFake("workspaces");
  api.seed.transcripts["s-wait"] = [railPrompt(1, "Old invoice from first chat"), railPrompt(2, "First chat tail")];
  api.seed.transcripts["s-perm"] = [railPrompt(1, "Other chat tail")];
  const open = api.sessionOpen.bind(api);
  vi.spyOn(api, "sessionOpen").mockImplementation(id => open(id, 1));
  let finish!: (value: Awaited<ReturnType<typeof api.sessionTranscriptPage>>) => void;
  vi.spyOn(api, "sessionTranscriptPage").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const { user } = await openChat(api);
  await user.keyboard("{Control>}f{/Control}");
  await user.type(screen.getByRole("searchbox", { name: "Find in chat" }), "invoice");
  await user.click(screen.getByRole("button", { name: "Load earlier history" }));
  await user.click(screen.getByRole("button", { name: api.seed.sessions.find(session => session.id === "s-perm")!.title }));
  await screen.findByText("Other chat tail");
  await user.keyboard("{Control>}f{/Control}");
  const find = screen.getByRole("searchbox", { name: "Find in chat" });
  await user.type(find, "invoice");
  await act(async () => finish({ items: [api.seed.transcripts["s-wait"]![0]!], has_more: false }));
  expect(find).toHaveValue("invoice");
  expect(screen.getByText("No results")).toBeVisible();
  expect(screen.queryByText("Old invoice from first chat")).toBeNull();
});

// S-CH-2, S-CH-12, S-VI-15
it("keeps expanded tool and subagent groups while their counts update", async () => {
  const api = previewFake("workspaces");
  api.seed.transcripts["s-wait"] = [railPrompt(1, "Check these files")];
  const { user } = await openChat(api);
  let seq = 1;
  const event = (event: TranscriptItem["event"]) => appendInChat(api, { seq: ++seq, at: "2026-11-25T09:00:00Z", event });
  event({ type: "tool_started", id: "one", name: "Bash", input: { command: "npm test" } });
  const tools = screen.getByRole("button", { name: /1 tool call/ });
  expect(tools).toHaveAttribute("aria-expanded", "true");
  await user.click(tools);
  expect(screen.queryByRole("button", { name: /Run npm test/ })).toBeNull();
  await user.click(tools);
  event({ type: "tool_started", id: "two", name: "Read", input: { file_path: "src/order.ts" } });
  expect(screen.getByRole("button", { name: /2 tool calls/ })).toBe(tools);
  expect(tools).toHaveAttribute("aria-expanded", "true");
  expect(tools).toHaveFocus();
  event({ type: "tool_finished", id: "two", ok: false, output_preview: "File not found" });
  expect(tools).toHaveTextContent("1 failed");
  expect(screen.getByText("File not found")).toBeVisible();
  expect(screen.getByRole("button", { name: /Run npm test/ }).querySelector('.state-glyph[data-visual="work"]')).toBeVisible();
  expect(screen.getByRole("button", { name: /Read order.ts/ }).querySelector('.state-glyph[data-visual="fail"]')).toBeVisible();
  expect(css).toMatch(/\.tg-row\.running \.tg-line \.state-glyph \{ color: var\(--running\)/);
  expect(css).toMatch(/\.tg-row\.failed \.tg-line \.state-glyph \{ color: var\(--error\)/);

  for (const id of ["one", "two"].map(id => `agent-${id}`)) {
    event({ type: "task_started", id, description: id, agent_type: "Explore", background: true });
  }
  const tasks = screen.getByRole("button", { name: /Started 2 subagents/ });
  expect(tasks).toHaveTextContent("2 running");
  await user.click(tasks);
  expect(tasks).toHaveAttribute("aria-expanded", "false");
  event({ type: "task_finished", id: "agent-one", status: "completed", summary: "Done", usage: null });
  expect(tasks).toHaveTextContent("1 running");
  expect(tasks).toHaveAttribute("aria-expanded", "false");
  await user.click(tasks);
  expect(screen.getByRole("button", { name: /agent-one/ })).toBeVisible();
});

it("navigates the focused transcript media viewer and returns to its opener", async () => {
  const api = previewFake("workspaces");
  const paths = ["C:\\w\\r10-first.png", "C:\\w\\r10-second.png"];
  let made = 0;
  const urls = vi.spyOn(URL, "createObjectURL").mockImplementation(() => `blob:r10-${++made}`);
  onTestFinished(() => urls.mockRestore());
  for (const path of paths) api.chatImages.set(path, { mime: "image/png", data: "iVBORw0KGgo=", size: 8 });
  api.seed.transcripts["s-wait"] = [{
    seq: 1, at: "2026-11-25T09:00:00Z",
    event: { type: "user_message", text: "Compare these pictures", attachments: paths, steered: false },
  }];
  const { user } = await openChat(api);
  await screen.findByRole("img", { name: "r10-second.png" });
  const opener = screen.getByRole("button", { name: "Open r10-first.png" });
  await user.click(opener);
  const dialog = await screen.findByRole("dialog", { name: "r10-first.png" });
  const actions = within(dialog).getByRole("toolbar", { name: "Picture actions" });
  expect(dialog).toContainElement(document.activeElement as HTMLElement);
  expect(within(actions).getByLabelText("Position")).toHaveTextContent("1 / 2");
  await user.keyboard("{ArrowRight}");
  expect(dialog).toHaveAccessibleName("r10-second.png");
  expect(within(actions).getByLabelText("Position")).toHaveTextContent("2 / 2");
  await user.click(within(actions).getByRole("button", { name: "Open with default app" }));
  await user.click(within(actions).getByRole("button", { name: "Show in folder" }));
  expect(api.calls).toContainEqual({ name: "openFile", args: ["s-wait", paths[1]] });
  expect(api.calls).toContainEqual({ name: "revealFile", args: ["s-wait", paths[1]] });
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(opener).toHaveFocus();
});

it("handoff_preview_matches_target", async () => {
  const api = previewFake("workspaces");
  const session = api.seed.sessions.find(s => s.id === "s-wait")!;
  const loadPreview = api.handoffPreview.bind(api);
  const previews: Array<() => Promise<void>> = [];
  const preview = vi.spyOn(api, "handoffPreview").mockImplementation((...args) =>
    new Promise(resolve => {
      const number = previews.length + 1;
      previews.push(async () => resolve({ ...await loadPreview(...args), brief: `Brief ${number}: ${args[1].agent}` }));
    }));
  const switchAgent = vi.spyOn(api, "sessionSwitchAgent").mockResolvedValue({ kind: "refused", block: "working" });
  const close = vi.fn();
  const { rerender, user } = renderWithApi(<Handoff session={session} close={close} />, api);
  const dialog = within(screen.getByRole("dialog"));
  const submit = dialog.getAllByRole("button")[1]!;
  expect(submit).toBeDisabled();
  expect(preview.mock.calls[0]?.[1]).toEqual({ agent: "codex", account_id: null });
  await act(previews[0]!);
  const textarea = () => dialog.queryByRole("textbox");
  expect(textarea()).toHaveValue("Brief 1: codex");

  rerender(<Handoff session={{ ...session, agent: "codex" }} close={close} />);
  expect(preview.mock.calls[1]?.[1]).toEqual({ agent: "claude", account_id: null });
  expect(submit).toBeDisabled();
  expect(textarea()).toBeNull();
  rerender(<Handoff session={session} close={close} />);
  await act(previews[1]!);
  expect(submit).toBeDisabled();
  expect(textarea()).toBeNull();
  await user.click(submit);
  expect(switchAgent).not.toHaveBeenCalled();

  await act(previews[2]!);
  expect(textarea()).toHaveValue("Brief 3: codex");
  await user.click(submit);
  expect(switchAgent).toHaveBeenCalledExactlyOnceWith(session.id, {
    target: { agent: "codex", account_id: null }, brief: "Brief 3: codex", remind_on_reset: false,
  });
});
it("keeps the edited handoff after a failed switch and restores focus on cancel", async () => {
  const { user, api } = await openChat();
  const preview = vi.spyOn(api, "handoffPreview");
  let refuse!: () => void;
  const switchAgent = vi.spyOn(api, "sessionSwitchAgent").mockImplementation(() =>
    new Promise(resolve => { refuse = () => resolve({ kind: "refused", block: "working" }); }));
  const opener = chatSessionRow();
  await user.click(chatSessionMenu().getByRole("menuitem", { name: "Switch agent" }));
  const dialog = within(await screen.findByRole("dialog"));
  const cancel = dialog.getByRole("button", { name: "Cancel" });
  expect(cancel).toHaveFocus();
  const brief = await dialog.findByLabelText("Handoff text");
  expect(preview).toHaveBeenCalledTimes(1);
  expect(switchAgent).not.toHaveBeenCalled();
  await user.clear(brief);
  await user.type(brief, "Reviewed");
  const submit = dialog.getByRole("button", { name: "Switch agent" });
  await user.dblClick(submit);
  await user.keyboard("{Enter>3/}");
  expect(switchAgent).toHaveBeenCalledExactlyOnceWith("s-wait", { target: { agent: "codex", account_id: null }, brief: "Reviewed", remind_on_reset: false });
  await act(async () => refuse());
  expect(await dialog.findByRole("alert")).toHaveTextContent(/working/i);
  expect(brief).toHaveValue("Reviewed");
  expect(fireEvent.keyDown(submit, { key: "Enter", repeat: true })).toBe(false);
  expect(fireEvent.keyDown(submit, { key: "Enter", keyCode: 229 })).toBe(false);
  expect(switchAgent).toHaveBeenCalledTimes(1);
  await user.click(cancel);
  expect(opener).toHaveFocus();
});

it("compacts only the current idle chat", async () => {
  const { api, user } = await openChat();
  await user.click(chatSessionMenu().getByRole("menuitem", { name: "Compact context" }));
  expect(api.calls.filter(c => c.name === "sessionCompact").map(c => c.args)).toEqual([["s-wait"]]);
});

it("routes file drops only to the active split and ignores the other permission card", async () => {
  const { api, user } = await openChat();
  await user.click(screen.getByRole("button", { name: api.seed.sessions.find(s => s.id === "s-perm")!.title }));
  await user.click(screen.getByRole("button", { name: "Pane actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Split right" }));
  await user.click(screen.getByRole("tab", { name: /UAT-95/ }));
  expect(screen.getAllByRole("log", { name: "Chat" })).toHaveLength(2);
  act(() => api.dropFiles(["C:/project/only-this-pane.txt"]));
  expect(screen.getAllByText("only-this-pane.txt")).toHaveLength(1);
  await user.keyboard("a");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
});

it("retries a failed local transcript without sending anything", async () => {
  const api = previewFake("chat-loss");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-wait", target: null });
  const { user } = renderWithApi(<App />, api);
  const transcript = within(await screen.findByRole("log", { name: "Chat" }));
  const retry = await transcript.findByRole("button", { name: "Try again" });
  expect(retry).not.toHaveFocus();
  await user.click(retry);
  await transcript.findByText(/KM-1108/);
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
});

it("shows the switch in the transcript and keeps an empty handoff unsent", async () => {
  const { user, api } = await openChat();
  await user.click(chatSessionMenu().getByRole("menuitem", { name: "Switch agent" }));
  const dialog = within(await screen.findByRole("dialog"));
  await user.clear(await dialog.findByLabelText("Handoff text"));
  await user.click(dialog.getByRole("button", { name: "Switch agent" }));
  await screen.findByText("Switched from Claude Code to Codex");
  expect(api.calls.filter(c => c.name === "sessionSwitchAgent")).toHaveLength(1);
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
});

it("keeps a live model update ahead of a delayed initial catalog", async () => {
  const api = previewFake("composer-menu");
  api.seed.settings.language = "en";
  const models = api.seed.modelsBySession!["s-wait"]!;
  let finish!: (rows: typeof models) => void;
  vi.spyOn(api, "sessionModels").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  await api.tabsOpen({ kind: "session", session_id: "s-wait", target: null });
  renderWithApi(<App />, api);
  await screen.findByRole("log");
  act(() => api.emit("models-changed", { session_id: "s-wait", models }));
  const button = await screen.findByRole("button", { name: /Model: Opus/ });
  await act(async () => finish([]));
  expect(button).toHaveTextContent("Opus");
});
