import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useSettings } from "../../state/settings";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { TerminalView } from "./TerminalView";

type Csi = (params: (number | number[])[]) => boolean;
const term = vi.hoisted(() => ({
  open: vi.fn(), write: vi.fn(), dispose: vi.fn(), loadAddon: vi.fn(), onData: vi.fn(), onSelectionChange: vi.fn(),
  getSelection: vi.fn(() => ""), attachCustomKeyEventHandler: vi.fn(), focus: vi.fn(), reset: vi.fn(), clearTextureAtlas: vi.fn(), paste: vi.fn(), clear: vi.fn(),
  options: {},
  registerLinkProvider: () => ({ dispose() {} }), parser: {
    registerOscHandler: vi.fn(() => ({ dispose: vi.fn() })),
    registerCsiHandler: vi.fn((_id: { prefix?: string; final: string }, _h: (params: (number | number[])[]) => boolean) => ({ dispose: vi.fn() })),
  },
  onBell: vi.fn(() => ({ dispose: vi.fn() })),
  cols: 80, rows: 24,
}));
vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(vi.fn(function () { return term; }), { strings: { promptLabel: "", tooMuchOutput: "" } }),
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: vi.fn(function () { return { fit: vi.fn() }; }) }));

const ssh = { id: "ssh:box", kind: "ssh" as const, name: "box", distro: null, enabled: true, target: "box", work_root: "/w" };
const remote = (over: Partial<Session> = {}) => mkSession({ id: "t1", mode: "terminal", host_id: ssh.id, state: "working", worktree: mkWorktree(), ...over });

let frames: FrameRequestCallback[] = [];
beforeEach(() => {
  vi.clearAllMocks();
  frames = [];
  vi.spyOn(window, "requestAnimationFrame").mockImplementation(cb => { frames.push(cb); return frames.length; });
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

async function show(session: Session, selectWithoutShift = true) {
  const api = new FakeApi();
  api.seed.hosts.push(ssh);
  api.seed.sessions.push(session);
  const view = renderWithApi(<TerminalView session={session} />, api);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, select_without_shift: selectWithoutShift } }));
  return { api, host: view.container.querySelector(".term-host")! as HTMLElement };
}
const csiSet = () => (term.parser.registerCsiHandler.mock.calls.find(([id]) => id.prefix === "?" && id.final === "h")?.[1]) as Csi | undefined;

// S-UB-12
test("a remote tmux terminal with the setting on swallows the mouse-mode requests", async () => {
  await show(remote());
  const handler = csiSet()!;
  for (const mode of [1000, 1002, 1003, 1005, 1006, 1015]) expect(handler([mode])).toBe(true);
  expect(handler([1049])).toBe(false);
  expect(handler([25])).toBe(false);
});

// S-UB-12
test("with the setting off, or on this computer, mouse requests reach xterm", async () => {
  await show(remote(), false);
  expect(csiSet()?.([1000]) ?? false).toBe(false);
  vi.clearAllMocks();
  await show(remote({ id: "t2", host_id: "local" }));
  expect(csiSet()?.([1000]) ?? false).toBe(false);
});

// S-UB-12
test("the wheel scrolls tmux history, at most one call per frame", async () => {
  const { api, host } = await show(remote());
  const scroll = vi.spyOn(api, "sessionScroll");
  fireEvent.wheel(host, { deltaY: -100 });
  fireEvent.wheel(host, { deltaY: -100 });
  expect(scroll).not.toHaveBeenCalled();
  act(() => { frames.splice(0).forEach(f => f(0)); });
  await waitFor(() => expect(scroll).toHaveBeenCalledTimes(1));
  expect(scroll).toHaveBeenCalledWith("t1", "up", 6);
  fireEvent.wheel(host, { deltaY: 100 });
  act(() => { frames.splice(0).forEach(f => f(0)); });
  await waitFor(() => expect(scroll).toHaveBeenLastCalledWith("t1", "down", 3));
});

// S-UB-12
test("a local terminal keeps xterm's own wheel", async () => {
  const { api, host } = await show(remote({ id: "t3", host_id: "local" }));
  const scroll = vi.spyOn(api, "sessionScroll");
  fireEvent.wheel(host, { deltaY: -100 });
  act(() => { frames.splice(0).forEach(f => f(0)); });
  expect(scroll).not.toHaveBeenCalled();
});

// S-UB-12
test("Xoá lịch sử cuộn takes two Ctrl K presses, then clears tmux and xterm", async () => {
  const { api, host } = await show(remote());
  const clear = vi.spyOn(api, "sessionClearHistory");
  fireEvent.focusIn(host);
  fireEvent.keyDown(host, { key: "k", ctrlKey: true });
  expect(clear).not.toHaveBeenCalled();
  expect(screen.getByRole("status")).toHaveTextContent("Bấm Ctrl+K lần nữa để xoá lịch sử cuộn");
  fireEvent.keyDown(host, { key: "k", ctrlKey: true });
  await waitFor(() => expect(clear).toHaveBeenCalledWith("t1"));
  expect(term.clear).toHaveBeenCalled();
});

// S-UB-12
test("the clear bar's button is the second press", async () => {
  const { api, host } = await show(remote());
  const clear = vi.spyOn(api, "sessionClearHistory");
  fireEvent.focusIn(host);
  fireEvent.keyDown(host, { key: "k", ctrlKey: true });
  fireEvent.click(screen.getByRole("button", { name: "Xoá lịch sử cuộn" }));
  await waitFor(() => expect(clear).toHaveBeenCalledWith("t1"));
});

// S-UB-13
test("a dropped remote terminal counts down to the next try, with Thử ngay and Dừng tự nối", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const { api } = await show(remote({ state: "disconnected", reconnect: { attempt: 1, next_in_s: 5 } }));
  const now = vi.spyOn(api, "sessionReconnect").mockResolvedValue();
  const stop = vi.spyOn(api, "sessionReconnectStop").mockResolvedValue();
  expect(screen.getByText("Mất kết nối · tự nối lại sau 5 giây")).toBeInTheDocument();
  await act(async () => { vi.advanceTimersByTime(2000); });
  expect(screen.getByText("Mất kết nối · tự nối lại sau 3 giây")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Thử ngay" }));
  expect(now).toHaveBeenCalledWith("t1");
  fireEvent.click(screen.getByRole("button", { name: "Dừng tự nối" }));
  expect(stop).toHaveBeenCalledWith("t1");
});

// S-UB-13
test("three dropped terminals on one SSH host retry only their own sessions", async () => {
  const api = new FakeApi();
  api.seed.hosts.push(ssh);
  const sessions = (["claude", "codex", "blank"] as const).map(agent =>
    remote({ id: `ssh-${agent}`, agent, state: "disconnected", reconnect: { attempt: 1, next_in_s: 5 } }));
  api.seed.sessions.push(...sessions);
  const retry = vi.spyOn(api, "sessionReconnect").mockResolvedValue();
  const create = vi.spyOn(api, "sessionCreate");
  renderWithApi(<>{sessions.map(session => <TerminalView key={session.id} session={session} />)}</>, api);
  const buttons = screen.getAllByRole("button", { name: "Thử ngay" });
  expect(buttons).toHaveLength(3);
  for (const button of buttons) fireEvent.click(button);
  expect(retry.mock.calls).toEqual(sessions.map(session => [session.id]));
  expect(create).not.toHaveBeenCalled();
});

test("no countdown when the session is not reconnecting", async () => {
  await show(remote({ state: "disconnected", reconnect: null }));
  expect(screen.queryByText(/tự nối lại sau/)).not.toBeInTheDocument();
});

// S-VM-11 (moved from the session header, M22-T01n): without a retry plan the card says so and reconnects on request only;
// repeat clicks wait for the request, and a failure lets the user try again
test("a dropped remote terminal without a retry plan offers Kết nối lại in its card", async () => {
  const { api } = await show(remote({ state: "disconnected", reconnect: null }));
  act(() => useHosts.setState({ hosts: [ssh] }));
  let reject!: (error: Error) => void;
  const reconnect = vi.spyOn(api, "sessionReconnect").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; })).mockResolvedValue(undefined);
  const card = screen.getByText("Mất kết nối").closest(".term-line-note")!;
  expect(card).toHaveAttribute("role", "status");
  expect(reconnect).not.toHaveBeenCalled();
  fireEvent.click(within(card as HTMLElement).getByRole("button", { name: "Kết nối lại" }));
  expect(screen.getByRole("button", { name: "Đang kết nối…" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Đang kết nối…" }));
  expect(reconnect).toHaveBeenCalledTimes(1);
  await act(async () => reject(new Error("Connection unavailable")));
  fireEvent.click(await screen.findByRole("button", { name: "Kết nối lại" }));
  await waitFor(() => expect(reconnect).toHaveBeenCalledTimes(2));
  expect(reconnect).toHaveBeenLastCalledWith("t1");
});

// S-VM-11 (M22-T01n): a disabled or unknown host cannot be reached; a terminal on this computer has no such card
test("Kết nối lại waits for an enabled host and is only for remote terminals", async () => {
  await show(remote({ state: "disconnected", reconnect: null }));
  expect(screen.getByRole("button", { name: "Kết nối lại" })).toBeDisabled();
  act(() => useHosts.setState({ hosts: [{ ...ssh, enabled: false }] }));
  expect(screen.getByRole("button", { name: "Kết nối lại" })).toBeDisabled();
  act(() => useHosts.setState({ hosts: [ssh] }));
  expect(screen.getByRole("button", { name: "Kết nối lại" })).toBeEnabled();
  const local = await show(mkSession({ id: "t2", mode: "terminal", host_id: "local", state: "disconnected", worktree: mkWorktree() }));
  expect(within(local.host.closest(".term") as HTMLElement).queryByRole("button", { name: "Kết nối lại" })).toBeNull();
});

// S-UB-12
test("the session menu offers Xoá lịch sử cuộn only for a remote tmux terminal", async () => {
  const { SessionMenu } = await import("../sidebar/SessionMenu");
  const api = new FakeApi();
  const view = renderWithApi(<SessionMenu session={remote()} x={0} y={0} onClose={vi.fn()} />, api);
  expect(screen.getByRole("menuitem", { name: "Xoá lịch sử cuộn…" })).toBeInTheDocument();
  view.unmount();
  renderWithApi(<SessionMenu session={remote({ host_id: "local" })} x={0} y={0} onClose={vi.fn()} />, api);
  expect(screen.queryByRole("menuitem", { name: "Xoá lịch sử cuộn…" })).not.toBeInTheDocument();
});

// S-UB-12
test("Esc takes the clear arming back", async () => {
  const { api, host } = await show(remote());
  const clear = vi.spyOn(api, "sessionClearHistory");
  fireEvent.focusIn(host);
  fireEvent.keyDown(host, { key: "k", ctrlKey: true });
  fireEvent.keyDown(host, { key: "Escape" });
  expect(screen.queryByRole("status")).not.toBeInTheDocument();
  fireEvent.keyDown(host, { key: "k", ctrlKey: true });
  expect(clear).not.toHaveBeenCalled();
});
