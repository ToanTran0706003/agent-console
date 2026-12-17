import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { AskQuestion } from "../bindings/AskQuestion";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

async function openChat() {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.sessions.find(s => s.id === "s-wait")!.host_id = "local";
  await api.tabsOpen({ kind: "session", session_id: "s-wait", target: null });
  const view = renderWithApi(<App />, api);
  await screen.findByRole("tab");
  return view;
}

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
  const dock = within(screen.getByRole("button", { name: "Collapse request" }).parentElement!);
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

  const dock = within(screen.getByRole("button", { name: "Collapse request" }).parentElement!);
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
  expect(await screen.findByText("Where should it go?")).toBeVisible();
  const dock = within(screen.getByRole("button", { name: "Collapse request" }).parentElement!);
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

it("shows local agent and worktree details", async () => {
  const { api } = await openChat();
  const details = within(screen.getByRole("complementary"));
  for (const name of ["Find in chat", "Compact context", "Switch agent"]) {
    expect(details.getByRole("button", { name }).querySelector("svg")).toBeInTheDocument();
  }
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
  await user.keyboard("{Escape}");
  expect(find).not.toBeInTheDocument();
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
});

it("previews a handoff and sends only the reviewed text once", async () => {
  const { user, api } = await openChat();
  const preview = vi.spyOn(api, "handoffPreview");
  const switchAgent = vi.spyOn(api, "sessionSwitchAgent").mockResolvedValue({ kind: "refused", block: "working" });
  await user.click(screen.getByRole("button", { name: "Switch agent" }));
  const dialog = within(await screen.findByRole("dialog"));
  const brief = await dialog.findByLabelText("Handoff text");
  expect(preview).toHaveBeenCalledTimes(1);
  expect(switchAgent).not.toHaveBeenCalled();
  await user.clear(brief);
  await user.type(brief, "Reviewed");
  await user.click(dialog.getByRole("button", { name: "Switch agent" }));
  expect(switchAgent).toHaveBeenCalledExactlyOnceWith("s-wait", { target: { agent: "codex", account_id: null }, brief: "Reviewed", remind_on_reset: false });
  expect(await dialog.findByRole("alert")).toHaveTextContent(/working/i);
});

it("compacts only the current idle chat", async () => {
  const { api, user } = await openChat();
  await user.click(screen.getByRole("button", { name: "Compact context" }));
  expect(api.calls.filter(c => c.name === "sessionCompact").map(c => c.args)).toEqual([["s-wait"]]);
});

it("routes file drops only to the active split and ignores the other permission card", async () => {
  const { api, user } = await openChat();
  await user.click(screen.getByRole("button", { name: api.seed.sessions.find(s => s.id === "s-perm")!.title }));
  await user.click(screen.getByRole("button", { name: "Split right" }));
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
  await user.click(screen.getByRole("button", { name: "Switch agent" }));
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
