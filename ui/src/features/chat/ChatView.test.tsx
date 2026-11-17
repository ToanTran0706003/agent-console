import { act, screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { subscribeTranscript, useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { ChatHeader } from "./ChatHeader";
import { ChatView } from "./ChatView";

// S-CH-9, S-TM-2
test("opening a session loads transcript, marks read, picks tab by mode", async () => {
  const api = new FakeApi(defaultSeed());
  const term = api.sessions.find(s => s.mode === "terminal")!;
  renderWithApi(<App />, api);
  await act(() => useUi.getState().openSession(term.id));
  expect(api.calls.some(c => c.name === "sessionOpen" && c.args[0] === term.id)).toBe(true);
  expect(useUi.getState().chatTab).toBe("terminal");
  expect(screen.getByRole("tab", { name: "Terminal" })).toHaveAttribute("aria-selected", "true");
});

// S-CH-1
test("header shows title, state label, branch tooltip with base", async () => {
  const s = mkSession({ title: "UAT-95", state: "needs_permission", cwd: "C:\\wt\\u", worktree: mkWorktree({ branch: "fix/total", base_ref: "develop" }) });
  renderWithApi(<ChatHeader session={s} />);
  expect(screen.getByRole("heading", { name: "UAT-95" })).toBeInTheDocument();
  expect(screen.getByText(/Cần quyền|Needs permission/)).toBeInTheDocument();
  expect(screen.getByText("fix/total").closest("[title]")).toHaveAttribute("title", expect.stringContaining("develop"));
});

// S-CH-1
test("agent pill only when not default", () => {
  renderWithApi(<ChatHeader session={mkSession({ agent: "codex" })} />);
  expect(screen.getByText("Codex")).toBeInTheDocument();
});

test("leaving chat blurs focus", async () => {
  const api = new FakeApi(defaultSeed());
  renderWithApi(<App />, api);
  await act(() => useUi.getState().openSession(api.sessions[0]!.id));
  act(() => useUi.getState().setView("grid"));
  // the last `sessionFocus`, not the last call: `App` also tells the core which chat is open (`uiSetOpenSession`) and the
  // split view that opens reads its panes (`sessionPeek`)
  expect(api.calls.filter(c => c.name === "sessionFocus").at(-1)).toMatchObject({ name: "sessionFocus", args: [null] });
});

test("transcript-appended appends to the store", async () => {
  const api = new FakeApi(defaultSeed());
  const off = subscribeTranscript(api);
  api.emit("transcript-appended", { session_id: "x", item: { seq: 1, at: "t", event: { type: "notice", text: "hi" } } });
  expect(useTranscript.getState().bySession.x).toHaveLength(1);
  off();
});

// Extras beyond the plan.
/** The chat view with the stores `App` would have loaded. */
async function renderChat(ui: ReactElement, api = new FakeApi()) {
  const r = renderWithApi(ui, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  return r;
}

test("the open session fills the view: header, the chat tab with its empty state, the other tabs' slots one at a time", async () => {
  const { user } = await renderChat(<ChatView />);
  act(() => useUi.getState().openSession("s-start")); // a session that has not started: nothing to read yet
  expect(await screen.findByRole("heading", { name: "oarfish" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Chat" })).toHaveAttribute("aria-selected", "true");
  expect(screen.getByTestId("chat-body")).toHaveTextContent("Chưa có tin nhắn");
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
  await user.click(screen.getByRole("tab", { name: "Terminal" }));
  expect(useUi.getState().chatTab).toBe("terminal");
  expect(screen.getByTestId("terminal-slot")).toBeInTheDocument();
  expect(screen.queryByTestId("chat-body")).toBeNull();
  await user.click(screen.getByRole("tab", { name: "Thay đổi" }));
  expect(screen.getByTestId("changes-slot")).toBeInTheDocument();
  expect(screen.getByRole("tabpanel")).toBeInTheDocument();
});

test("a sessionId prop wins over the open session; an unknown or no session shows the empty message", async () => {
  await renderChat(<ChatView sessionId="s-wait" />);
  act(() => useUi.setState({ currentSessionId: "s-run" }));
  expect(screen.getByRole("heading", { name: "UAT-95 làm tròn tiền" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Tối ưu truy vấn" })).toBeNull();
});

test("no open session, or one that is gone, shows the empty message", async () => {
  await renderChat(<ChatView />);
  expect(screen.getByText(/Chọn một phiên bên trái/)).toBeInTheDocument();
  act(() => useUi.setState({ currentSessionId: "nope" }));
  expect(screen.getByText(/Chọn một phiên bên trái/)).toBeInTheDocument();
});

// S-CH-1
test("Details toggles the details pane and says whether it is on", async () => {
  const { user } = await renderChat(<ChatHeader session={mkSession()} />);
  const details = screen.getByRole("button", { name: "Chi tiết" });
  expect(details).toHaveAttribute("aria-pressed", "false");
  await user.click(details);
  expect(useUi.getState().detailsOpen).toBe(true);
  expect(details).toHaveAttribute("aria-pressed", "true");
});

test("the header's tabs are a tablist; a worktree-less session shows its folder instead of a branch", () => {
  renderWithApi(<ChatHeader session={mkSession({ cwd: "C:\\notes\\ideas", worktree: null })} />);
  expect(screen.getByRole("tablist")).toBeInTheDocument();
  expect(screen.getAllByRole("tab").map(t => t.textContent)).toEqual(["Chat", "Terminal", "Thay đổi"]);
  expect(screen.getByText("ideas").closest("[title]")).toHaveAttribute("title", "C:\\notes\\ideas");
});

// S-GL-7
test("each state shows its label with the status colour", () => {
  const cases = [
    ["working", "Đang làm", "work"],
    ["needs_permission", "Cần quyền", "attention"],
    ["error", "Lỗi", "fail"],
    ["done", "Xong", "done"],
    ["sleeping", "Đang ngủ", "idle"],
  ] as const;
  for (const [state, label, look] of cases) {
    const { unmount } = renderWithApi(<ChatHeader session={mkSession({ state })} />);
    const chip = screen.getByText(label).closest(".cchip");
    expect(chip, state).not.toBeNull();
    expect(chip?.querySelector(`.wst.${look}`), state).not.toBeNull();
    unmount();
  }
});

test("the agent pill is judged against the saved default agent", async () => {
  const api = new FakeApi();
  api.seed.settings.default_agent = "codex";
  const { rerender } = await renderChat(<ChatHeader session={mkSession({ agent: "codex" })} />, api);
  expect(screen.queryByText("Codex")).toBeNull();
  rerender(<ChatHeader session={mkSession({ agent: "claude" })} />);
  expect(screen.getByText("Claude Code")).toBeInTheDocument();
  rerender(<ChatHeader session={mkSession({ agent: "blank" })} />);
  expect(screen.getByText("Terminal trống")).toBeInTheDocument();
});

test("opening a session loads its transcript into the store, expands its project, and focuses it", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  await act(async () => useUi.getState().openSession("s-perm"));
  expect(useTranscript.getState().bySession["s-perm"]?.at(-1)?.event).toMatchObject({ type: "permission_requested", request_id: "req-1" });
  expect(useUi.getState().openProjects.has("b")).toBe(true);
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-perm", chatTab: "chat" });
});

test("a failed open is flashed and leaves the view on the session", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  api.failNext("sessionOpen", "database is locked");
  await act(async () => useUi.getState().openSession("s-run"));
  expect(useFlash.getState().text).toBe("database is locked");
  expect(useUi.getState().currentSessionId).toBe("s-run");
});

test("coming back to the chat view focuses the session again; leaving with no session says nothing", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  act(() => useUi.getState().setView("grid"));
  expect(api.calls.some(c => c.name === "sessionFocus")).toBe(false);
  await act(async () => useUi.getState().openSession("s-run"));
  act(() => useUi.getState().setView("settings"));
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: [null] });
  act(() => useUi.getState().setView("chat"));
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: ["s-run"] });
  act(() => useUi.getState().openSettings("projects"));
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: [null] });
});

test("the open session being deleted empties the view", async () => {
  const api = new FakeApi();
  renderWithApi(<App />, api);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  await act(async () => useUi.getState().openSession("s-run"));
  expect(await screen.findByRole("heading", { name: "Tối ưu truy vấn" })).toBeInTheDocument();
  await act(async () => {
    await api.sessionDelete("s-run", false);
  });
  expect(screen.queryByRole("heading", { name: "Tối ưu truy vấn" })).toBeNull();
  expect(screen.getByText(/Chọn một phiên bên trái/)).toBeInTheDocument();
});
