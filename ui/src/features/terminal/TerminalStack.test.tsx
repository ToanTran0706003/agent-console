import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { SessionState } from "../../bindings/SessionState";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";

const ids = ["term-a", "term-b", "term-c", "term-d"];
const failure = vi.hoisted(() => ({ id: "", chat: false }));
vi.mock("../../next/ChatView", async importOriginal => {
  const actual = await importOriginal<typeof import("../../next/ChatView")>();
  return { ...actual, ChatView: (props: Parameters<typeof actual.ChatView>[0]) => {
    if (failure.chat && useUi.getState().currentSessionId === "s-run") throw new Error("Chat column failed");
    return <actual.ChatView {...props} />;
  } };
});
vi.mock("./TerminalView", async importOriginal => {
  const actual = await importOriginal<typeof import("./TerminalView")>();
  return { ...actual, TerminalView: (props: Parameters<typeof actual.TerminalView>[0]) => {
    if (props.session.id === failure.id) throw new Error("Terminal render failed");
    return <actual.TerminalView {...props} />;
  } };
});

async function renderTerminals(firstState: SessionState = "waiting_input") {
  const api = new FakeApi();
  api.seed.sessions.push(...ids.map((id, index) => mkSession({
    id, mode: "terminal", title: id, state: index === 0 ? firstState : "waiting_input",
  })));
  api.seed.sessions.push(mkSession({ id: "team-terminal", title: "team-terminal", mode: "terminal", team: { role: "lead" } }));
  api.seed.filesBySession[ids[0]!] = { "a.txt": "hello" };
  api.seed.gitStatusBySession[ids[0]!] = {
    branch: "demo/x", upstream: null, ahead: 0, behind: 0,
    files: [{ path: "a.txt", index: ".", worktree: "M", renamed_from: null }],
  };
  const open = vi.spyOn(Terminal.prototype, "open");
  const dispose = vi.spyOn(Terminal.prototype, "dispose");
  const focus = vi.spyOn(Terminal.prototype, "focus");
  const keys = vi.spyOn(Terminal.prototype, "attachCustomKeyEventHandler");
  const fit = vi.spyOn(FitAddon.prototype, "fit");
  const resize = new Map<Element, () => void>();
  vi.spyOn(window, "ResizeObserver").mockImplementation(function (callback) {
    const observer: ResizeObserver = {
      observe: node => { resize.set(node, () => callback([], observer)); },
      unobserve: node => { resize.delete(node); },
      disconnect() {},
    };
    return observer;
  });
  const view = renderWithApi(<App />, api);
  await screen.findByTestId("shell-empty");
  const show = async (id: string) => {
    await act(async () => useUi.getState().openSession(id));
    await screen.findByRole("region", { name: id });
  };
  return { api, show, open, dispose, focus, keys, fit, resize, container: view.container };
}

afterEach(() => { vi.restoreAllMocks(); failure.id = ""; failure.chat = false; });

// S-RS-19: a page-level chat failure must not dispose the separately kept terminal stack.
test("chat_crash_then_session_change_keeps_terminal_hosts", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  const { show, open, api } = await renderTerminals();
  await show(ids[0]!);
  const host = open.mock.calls[0]![0]!;
  failure.chat = true;
  await act(async () => useUi.getState().openSession("s-run"));
  expect(await screen.findByText(/Chat column failed/)).toBeInTheDocument();
  expect(host).toBeInTheDocument();
  failure.chat = false;
  await act(async () => useUi.getState().openSession("s-wait"));
  expect(await screen.findByTestId("chat-body")).toBeVisible();
  await show(ids[0]!);
  expect(screen.getByTestId("terminal-slot")).toContainElement(host);
  expect(api.calls.filter(c => c.name === "ptyOpen" && c.args[0] === ids[0])).toHaveLength(1);
});

// S-RS-19
test("terminal_failure_keeps_other_terminals_and_the_chat", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  const { show, open, api } = await renderTerminals();
  await show(ids[0]!);
  const healthyHost = open.mock.calls[0]![0]!;
  await show(ids[1]!);
  failure.id = ids[1]!;
  await show(ids[0]!);
  expect(healthyHost).toBeInTheDocument();
  await act(async () => useUi.getState().openSession(ids[1]!));
  expect(await screen.findByText("Không hiển thị được phần này.")).toBeInTheDocument();
  await act(async () => useUi.getState().openSession("s-run"));
  expect(await screen.findByTestId("chat-body")).toBeVisible();
  await show(ids[0]!);
  expect(screen.getByTestId("terminal-slot")).toContainElement(healthyHost);
  expect(api.calls.filter(c => c.name === "ptyOpen" && c.args[0] === ids[0])).toHaveLength(1);
});

// S-TM-5
test("switching_back_keeps_scrollback", async () => {
  const { api, show, open } = await renderTerminals();
  await show(ids[0]!);
  const host = open.mock.calls[0]![0]!;
  await act(async () => useUi.getState().setView("settings"));
  expect(host.closest("[hidden][inert]")).toBeInTheDocument();
  await show(ids[0]!);
  expect(screen.getByTestId("terminal-slot")).toContainElement(host);
  for (const viewer of [
    { kind: "diff", group: "changes", path: "a.txt", sessionId: ids[0]! },
    { kind: "file", path: "a.txt", sessionId: ids[0]! },
  ] as const) {
    act(() => useUi.getState().openViewer(viewer));
    await waitFor(() => expect(screen.queryByTestId("terminal-slot")).toBeNull());
    await act(async () => useUi.getState().closeViewer());
  }
  await show(ids[1]!);
  await act(async () => useUi.getState().openSession("s-run"));
  expect(await screen.findByTestId("chat-body")).toBeVisible();
  expect(host.closest("[hidden][inert]")).toBeInTheDocument();
  await show("team-terminal");
  expect(document.querySelector(".team-stage")).toContainElement(screen.getByTestId("terminal-slot"));
  await show(ids[0]!);
  expect(api.calls.filter(c => c.name === "ptyOpen" && c.args[0] === ids[0])).toHaveLength(1);
  expect(screen.getByTestId("terminal-slot")).toContainElement(host);
});

// S-TM-5
test.each(["before", "after"] as const)("local_terminal_spawn_replays_backlog_once (%s first reply)", async timing => {
  const { api, show, open } = await renderTerminals("exited");
  const id = ids[0]!;
  const session = api.seed.sessions.find(session => session.id === id)!;

  let content = "";
  const pendingWrites: Array<() => void> = [];
  const flushWrites = () => {
    while (pendingWrites.length) pendingWrites.shift()!();
  };
  vi.spyOn(Terminal.prototype, "write").mockImplementation((data, callback) => {
    pendingWrites.push(() => {
      content += data;
      callback?.();
    });
  });
  const reset = vi.spyOn(Terminal.prototype, "reset").mockImplementation(() => { content = ""; });
  const subscribers: Array<(data: string) => void> = [];
  const spawned = () => {
    session.state = "starting";
    api.emit("session-changed", { ...session });
  };
  let finishFirstOpen!: () => void;
  const firstReply = new Promise<void>(resolve => { finishFirstOpen = resolve; });
  vi.spyOn(api, "ptyOpen").mockImplementation(async (_, _cols, _rows, onData) => {
    subscribers.push(onData);
    if (subscribers.length === 1) {
      if (timing === "before") spawned();
      onData("AB");
      if (timing === "before") await firstReply;
    } else {
      onData("AB");
    }
    // as the core answers: the number of this view's subscription (S-RS-4)
    return { subscription: subscribers.length };
  });

  await show(id);
  if (timing === "after") {
    flushWrites();
    expect(content).toBe("AB");
    expect(reset).not.toHaveBeenCalled();
    await act(async () => spawned());
  }
  // opens of one view run one after another: the second starts once the first has ended
  await act(async () => finishFirstOpen());
  await waitFor(() => expect(subscribers).toHaveLength(2));
  flushWrites();
  expect(content).toBe("AB");

  act(() => {
    subscribers[0]!("late");
    subscribers[1]!("C");
  });
  flushWrites();
  expect(content).toBe("ABC");
  expect(reset.mock.contexts).toEqual([open.mock.instances[0]]);
});

// S-TM-5: the core keeps one subscriber per PTY and sets it when an open ends (pty.rs watch), so an older, slower open
// must not end after a newer one.
test("overlapping_opens_leave_the_newest_subscriber_live", async () => {
  const { api, show } = await renderTerminals("exited");
  const id = ids[0]!;
  const session = api.seed.sessions.find(session => session.id === id)!;
  let content = "";
  vi.spyOn(Terminal.prototype, "write").mockImplementation((data, callback) => {
    content += data;
    callback?.();
  });
  vi.spyOn(Terminal.prototype, "reset").mockImplementation(() => { content = ""; });
  let subscriber: ((data: string) => void) | null = null;
  let finishFirst!: () => void;
  const first = new Promise<void>(resolve => { finishFirst = resolve; });
  let calls = 0;
  vi.spyOn(api, "ptyOpen").mockImplementation(async (_id, _cols, _rows, onData) => {
    calls += 1;
    if (calls === 1) {
      // the spawn is reported while this open is still running
      session.state = "starting";
      api.emit("session-changed", { ...session });
      await first;
    }
    subscriber = onData;
    return { subscription: calls };
  });

  await show(id);
  await act(async () => { finishFirst(); });
  await waitFor(() => expect(calls).toBe(2));
  act(() => subscriber!("LIVE"));
  expect(content).toContain("LIVE");
});

// S-TM-5
test("sleeping_local_terminal_reattaches_while_hidden", async () => {
  const { api, show, open } = await renderTerminals();
  const id = ids[0]!;
  const opens = () => api.calls.filter(call => call.name === "ptyOpen" && call.args[0] === id);
  const write = vi.spyOn(Terminal.prototype, "write");
  await show(id);
  const first = open.mock.instances[0];
  await show(ids[1]!);
  expect(opens()).toHaveLength(1);

  await act(async () => {
    // FakeApi's sleep only changes state. End the old PTY so it loses its subscriber too.
    await api.ptyKill(id);
    await api.sessionSleep(id);
  });
  expect(opens()).toHaveLength(1);
  await act(async () => { await api.sessionWake(id); });
  expect(opens()).toHaveLength(2);
  write.mockClear();
  await act(async () => { await api.ptyWrite(id, "output from the new PTY"); });
  await show(id);
  expect(write.mock.calls).toEqual([["output from the new PTY", expect.any(Function)]]);
  expect(write.mock.contexts).toEqual([first]);
  expect(opens()).toHaveLength(2);
});

// S-TM-5
test("terminal_opened_during_sleep_reattaches_on_wake_while_hidden", async () => {
  const { api, show, open } = await renderTerminals();
  const id = ids[0]!;
  await api.ptyOpen(id, 80, 24, () => {});
  await act(async () => { await api.sessionSleep(id); });

  const opens = () => api.calls.filter(call => call.name === "ptyOpen" && call.args[0] === id);
  const write = vi.spyOn(Terminal.prototype, "write");
  await show(id);
  const terminal = open.mock.instances[0];
  expect(opens()).toHaveLength(2);
  expect(write.mock.contexts).toContain(terminal);

  // Stop the old PTY while leaving the session sleeping, as the local core does.
  await act(async () => { await api.ptyKillAll(); });
  await show(ids[1]!);
  expect(open.mock.calls[0]![0]!.closest("[hidden][inert]")).toBeInTheDocument();
  await act(async () => { await api.sessionWake(id); });
  expect(opens()).toHaveLength(3);

  write.mockClear();
  await act(async () => { await api.ptyWrite(id, "output after Wake"); });
  expect(write.mock.calls).toEqual([["output after Wake", expect.any(Function)]]);
  expect(write.mock.contexts).toEqual([terminal]);
  await show(id);
  expect(opens()).toHaveLength(3);
});

// S-TM-5
test("fourth_terminal_disposes_least_recent", async () => {
  const { api, show, open, dispose } = await renderTerminals();
  for (const id of [ids[0]!, ids[1]!, ids[2]!, ids[0]!]) await show(id);
  const oldest = open.mock.instances[1];
  dispose.mockClear();
  await show(ids[3]!);
  expect(dispose.mock.contexts).toEqual([oldest]);
  await show(ids[1]!);
  expect(api.calls.filter(c => c.name === "ptyOpen" && c.args[0] === ids[1])).toHaveLength(2);
});

test("failed_reconnect_reenables_the_remounted_terminal_card", async () => {
  const { api, show } = await renderTerminals("disconnected");
  const id = ids[0]!;
  const session = api.seed.sessions.find(candidate => candidate.id === id)!;
  session.host_id = "wsl:Ubuntu";
  act(() => api.emit("session-changed", { ...session }));

  let reject!: (error: Error) => void;
  vi.spyOn(api, "sessionReconnect").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  await show(id);
  const original = screen.getByRole("button", { name: "Kết nối lại" });
  expect(original).toBeEnabled();
  fireEvent.click(original);
  expect(original).toBeDisabled();

  for (const other of ids.slice(1)) await show(other);
  expect(original).not.toBeInTheDocument();
  await show(id);
  const remounted = screen.getByRole("button", { name: "Đang kết nối…" });
  expect(remounted).toBeDisabled();

  await act(async () => reject(new Error("connection failed")));
  expect(remounted).toBeEnabled();
  expect(remounted).toHaveAccessibleName("Kết nối lại");
});

// S-TM-5
test("hidden_terminal_takes_no_focus_or_keys", async () => {
  const { show, open, focus, keys, fit, resize, container } = await renderTerminals();
  await show(ids[0]!);
  const first = open.mock.instances[0];
  const firstKeys = keys.mock.calls[0]![0];
  act(() => firstKeys(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, cancelable: true })));
  const find = screen.getByRole("search");
  await show(ids[1]!);
  const host = open.mock.calls[0]![0]!;
  expect(host.closest("[hidden][inert][aria-hidden=true]")).toBeInTheDocument();
  expect(focus.mock.contexts.at(-1)).toBe(open.mock.instances[1]);

  const hiddenFind = new KeyboardEvent("keydown", { key: "f", ctrlKey: true, cancelable: true });
  expect(firstKeys(hiddenFind)).toBe(false);
  expect(hiddenFind.defaultPrevented).toBe(false);
  const before = fit.mock.calls.length;
  act(() => resize.get(host)!());
  expect(fit).toHaveBeenCalledTimes(before);
  expect(screen.queryByRole("search")).toBeNull();
  await show(ids[0]!);
  expect(focus.mock.contexts.at(-1)).toBe(first);
  expect(fit.mock.calls.length).toBeGreaterThan(before);
  expect(screen.getByRole("search")).toBe(find);
  expect(container.querySelectorAll(".term-find")).toHaveLength(1);
});

// S-TM-5
test("deleted_session_disposes_view", async () => {
  const { api, show, open, dispose } = await renderTerminals();
  // M28-T07: deleting the open session selects the tab used before it in its workspace (else the home screen), so the
  // kept view shares the deleted one's workspace
  for (const id of [ids[1]!, ids[2]!]) api.sessions.find(session => session.id === id)!.worktree = mkWorktree({ id: "wt-term" });
  await show(ids[0]!);
  const removed = open.mock.instances[0];
  await show(ids[1]!);
  dispose.mockClear();
  act(() => api.emit("session-removed", { id: ids[0]! }));
  expect(dispose.mock.contexts).toEqual([removed]);
  expect(open.mock.calls[0]![0]).not.toBeInTheDocument();
  expect(screen.getByTestId("terminal-slot")).toBeVisible();

  await show(ids[2]!);
  const kept = open.mock.calls[1]![0]!;
  act(() => api.emit("session-removed", { id: ids[2]! }));
  expect(dispose.mock.contexts).toEqual([removed, open.mock.instances[2]]);
  expect(screen.getByTestId("terminal-slot")).toContainElement(kept);
  expect(kept).toBeVisible();
});
