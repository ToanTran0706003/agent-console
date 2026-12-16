import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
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

it("preserves drafts by tab and sends once after composition", async () => {
  const { user, api } = await openChat();
  const box = await screen.findByRole("textbox", { name: /Message/ });
  await user.type(box, "draft");
  await user.click(screen.getByRole("button", { name: api.seed.sessions.find(s => s.id === "s-perm")!.title }));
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
