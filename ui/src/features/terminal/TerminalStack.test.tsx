import { act, screen, waitFor } from "@testing-library/react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";

const ids = ["term-a", "term-b", "term-c", "term-d"];

async function renderTerminals() {
  const api = new FakeApi();
  api.seed.sessions.push(...ids.map(id => mkSession({ id, mode: "terminal", title: id })));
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
    await screen.findByRole("heading", { name: id });
  };
  return { api, show, open, dispose, focus, keys, fit, resize, container: view.container };
}

afterEach(() => vi.restoreAllMocks());

// S-TM-5
test("switching_back_keeps_scrollback", async () => {
  const { api, show, open } = await renderTerminals();
  await show(ids[0]!);
  const host = open.mock.calls[0]![0]!;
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
  expect(write.mock.calls).toEqual([["output from the new PTY"]]);
  expect(write.mock.contexts).toEqual([first]);
  expect(opens()).toHaveLength(2);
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
  expect(kept.closest("[hidden][inert]")).toBeInTheDocument();
  expect(screen.getByTestId("shell-empty")).toBeVisible();
});
