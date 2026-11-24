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
import chatCss from "./chat.css?raw";
import toolbarCss from "./toolbar.css?raw";
import primitivesCss from "../../ui/primitives.css?raw";
import tokensCss from "../../styles/tokens.css?raw";
import composerCss from "./composer.css?raw";
import permissionCss from "./permission.css?raw";

// S-CH-1, S-CH-2: P4 column, Messenger D3 override and compact header.
test("P4 chat keeps a shared centred column and quiet assistant output", () => {
  for (const [css, selector] of [[chatCss, ".tr-list"], [composerCss, ".composer"]]) {
    const rule = css!.slice(css!.indexOf(`${selector} {`)).split("}")[0]!;
    expect(rule).toContain("max-width: var(--chat-width, var(--chat-max))");
    expect(rule).toContain("width: calc(100% - 48px)");
    expect(rule).toContain("margin: 0 auto");
  }
  expect(permissionCss).toMatch(/\.permcard\s*\{[^}]*width: 100%/);
  expect(chatCss).toMatch(/\.ch\s*\{[^}]*height: 48px/);
  expect(chatCss).toMatch(/\.tr-row\.mine\s*\{[^}]*justify-content: flex-end/);
  expect(chatCss).toMatch(/\.tr-row\.mine \.stack\s*\{[^}]*max-width: 85%/);
  expect(chatCss).toMatch(/\.tr-row\.mine \.bub\s*\{[^}]*border-radius: 10px/);
  expect(chatCss.match(/\.bub\s*\{([^}]+)\}/)?.[1]).not.toContain("background:");
  expect(chatCss).not.toContain("tr-in");
  expect(composerCss).toContain("box-shadow: 0 0 0 3px var(--ring-halo)");
});

// S-CH-4: empty transcript has actions and the session shortcut.
test("the empty transcript offers a primary action that focuses its composer", async () => {
  const { api, user } = await renderChat(<ChatView sessionId="s-start" />);
  await act(() => useTranscript.getState().fetch(api, "s-start"));
  const write = screen.getByRole("button", { name: "Viết tin nhắn" });
  expect(write).toHaveClass("btn-default");
  expect(screen.getByText("Ctrl N", { selector: ".chat-empty .kbd" })).toBeInTheDocument();
  await user.click(write);
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toHaveFocus();
});

// S-CH-9, S-TM-2
test("opening a session loads its transcript and marks it read; it shows what the session was made as: a terminal session its terminal, a chat session its chat", async () => {
  const api = new FakeApi(defaultSeed());
  const term = api.sessions.find(s => s.mode === "terminal")!;
  renderWithApi(<App />, api);
  await act(() => useUi.getState().openSession(term.id));
  expect(api.calls.some(c => c.name === "sessionOpen" && c.args[0] === term.id)).toBe(true);
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
  expect(screen.queryByTestId("chat-body")).toBeNull();
  await act(() => useUi.getState().openSession("s-run"));
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
});

// S-CH-1
test("header shows title, state label, branch tooltip with base", async () => {
  const s = mkSession({ title: "UAT-95", state: "needs_permission", cwd: "C:\\wt\\u", worktree: mkWorktree({ branch: "fix/total", base_ref: "develop" }) });
  renderWithApi(<ChatHeader session={s} />);
  expect(screen.getByRole("heading", { name: "UAT-95" })).toBeInTheDocument();
  expect(screen.getByText(/Cần quyền|Needs permission/)).toBeInTheDocument();
  expect(screen.getByText("fix/total").closest(".brpill")).toHaveAttribute("aria-label", expect.stringContaining("develop"));
});

test("H1 header state does not acquire the composer's background, hover or pointer cursor", () => {
  const stylesheet = document.createElement("style");
  stylesheet.textContent = tokensCss + primitivesCss + chatCss + toolbarCss;
  document.head.appendChild(stylesheet);
  try {
    renderWithApi(<ChatHeader session={mkSession({ state: "working" })} />);
    const state = screen.getByText("Đang làm");
    expect(state).toHaveClass("ch-state");
    expect(state).not.toHaveClass("cchip");
    expect(getComputedStyle(state).backgroundColor).toBe("rgba(0, 0, 0, 0)");
    expect(getComputedStyle(state).cursor).toBe("auto");
    expect(chatCss).not.toMatch(/\.ch-state[^{}]*:hover/);
    const composer = document.createElement("button");
    composer.className = "btn btn-ghost btn-xs cchip";
    document.body.appendChild(composer);
    expect(getComputedStyle(composer).cursor).toBe("pointer");
    expect(getComputedStyle(composer).height).toBe("24px");
    composer.remove();
  } finally {
    stylesheet.remove();
  }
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
  const release = useTranscript.getState().retain("x");
  const off = subscribeTranscript(api);
  api.emit("transcript-appended", { session_id: "x", item: { seq: 1, at: "t", event: { type: "notice", text: "hi" } } });
  expect(useTranscript.getState().bySession.x).toHaveLength(1);
  off();
  release();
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

// S-CH-1, S-TM-2
test("the open session fills the view: the header, then only what it was made as, with no tab strip", async () => {
  const { api } = await renderChat(<ChatView />);
  act(() => useUi.getState().openSession("s-start")); // a session that has not started: nothing to read yet
  expect(await screen.findByRole("heading", { name: "oarfish" })).toBeInTheDocument();
  expect(screen.getByTestId("chat-body")).toHaveTextContent("Chưa có tin nhắn");
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toBeInTheDocument(); // the message box
  expect(screen.queryByRole("tablist")).toBeNull();
  expect(screen.queryByRole("tab")).toBeNull();
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
  act(() => useUi.getState().openSession("s-sleep")); // a terminal session
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
  expect(screen.queryByTestId("chat-body")).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull(); // nobody to message: the agent runs in the terminal
  expect(screen.queryByRole("tablist")).toBeNull();
  // a chat session never gets a terminal of its own: the plain shell it used to have on a tab is gone from the UI
  expect(api.calls.filter(c => c.name === "ptyOpen").map(c => c.args[0])).toEqual(["s-sleep"]);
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

// S-CH-1
test("the header has no tabs and still offers Sleep and Details; a worktree-less session shows its folder instead of a branch", () => {
  renderWithApi(<ChatHeader session={mkSession({ cwd: "C:\\notes\\ideas", worktree: null, state: "working" })} />);
  expect(screen.queryByRole("tablist")).toBeNull();
  expect(screen.queryByRole("tab")).toBeNull();
  expect(screen.getAllByRole("button").map(b => b.textContent)).toEqual(["Cho ngủ", "Chi tiết"]);
  expect(screen.getByText("ideas").closest(".brpill")).toHaveAttribute("aria-label", "C:\\notes\\ideas");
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
    const chip = screen.getByText(label).closest(".ch-state");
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
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-perm" });
});

test("a failed open is flashed and leaves the view on the session", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  api.failNext("sessionOpen", "database is locked");
  await act(async () => useUi.getState().openSession("s-run"));
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "database is locked" });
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
