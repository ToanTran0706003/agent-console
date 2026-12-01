import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { ScrollState } from "../../bindings/ScrollState";
import type { Session } from "../../bindings/Session";
import { FakeApi } from "../../ipc/fake";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TerminalView } from "./TerminalView";

const term = vi.hoisted(() => ({
  open: vi.fn(), write: vi.fn(), dispose: vi.fn(), loadAddon: vi.fn(), onData: vi.fn(), onSelectionChange: vi.fn(),
  getSelection: vi.fn(() => ""), attachCustomKeyEventHandler: vi.fn(), focus: vi.fn(), reset: vi.fn(), clearTextureAtlas: vi.fn(), paste: vi.fn(), clear: vi.fn(),
  options: {},
  registerLinkProvider: () => ({ dispose() {} }), parser: { registerOscHandler: vi.fn(() => ({ dispose: vi.fn() })), registerCsiHandler: vi.fn(() => ({ dispose: vi.fn() })) },
  onBell: vi.fn(() => ({ dispose: vi.fn() })),
  cols: 80, rows: 24,
}));
vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(vi.fn(function () { return term; }), { strings: { promptLabel: "", tooMuchOutput: "" } }),
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: vi.fn(function () { return { fit: vi.fn() }; }) }));

const ssh = { id: "ssh:box", kind: "ssh" as const, name: "box", distro: null, enabled: true, target: "box", work_root: "/w" };
const local = () => mkSession({ id: "s1", mode: "terminal", state: "working" });
const remote = () => mkSession({ id: "t1", mode: "terminal", host_id: ssh.id, state: "working", worktree: mkWorktree() });
const STALLED = "[pty_input_stalled] PTY input stalled: s1";
const LINE = "Không gửi được phím tới terminal: Terminal đang không nhận phím";

let frames: FrameRequestCallback[] = [];
beforeEach(() => {
  vi.clearAllMocks();
  frames = [];
  vi.spyOn(window, "requestAnimationFrame").mockImplementation(cb => { frames.push(cb); return frames.length; });
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

/** The view on `session`; `type` is what xterm calls with the user's keys. */
async function show(session: Session) {
  const api = new FakeApi();
  api.seed.hosts.push(ssh);
  api.seed.sessions.push(session);
  const view = renderWithApi(<TerminalView session={session} />, api);
  await waitFor(() => expect(term.onData).toHaveBeenCalled());
  const type = term.onData.mock.calls[0]![0] as (data: string) => void;
  return { api, host: view.container.querySelector(".term-host")! as HTMLElement, type };
}

/** Every ptyWrite stays in flight until the test settles it. */
function holdWrites(api: FakeApi) {
  const held: { resolve(): void; reject(error: Error): void }[] = [];
  const write = vi.spyOn(api, "ptyWrite").mockImplementation(() => new Promise<void>((resolve, reject) => { held.push({ resolve, reject }); }));
  return { held, sent: () => write.mock.calls.map(call => call[1]) };
}

// S-RS-3
test("key_with_nothing_in_flight_is_sent_at_once", async () => {
  const { api, type } = await show(local());
  const { sent } = holdWrites(api);
  act(() => type("a"));
  expect(sent()).toEqual(["a"]);
});

// S-RS-3
test("keys_typed_while_a_write_is_pending_go_in_one_call_in_order", async () => {
  const { api, type } = await show(local());
  const { held, sent } = holdWrites(api);
  act(() => { type("a"); type("b"); type("c"); });
  expect(sent()).toEqual(["a"]);
  await act(async () => { held[0]!.resolve(); });
  await waitFor(() => expect(sent()).toEqual(["a", "bc"]));
});

// S-RS-3
test("write_error_shown_once_until_a_write_succeeds", async () => {
  const { api, type } = await show(local());
  const { held } = holdWrites(api);
  act(() => type("a"));
  await act(async () => { held[0]!.reject(new Error(STALLED)); });
  expect(await screen.findByText(LINE)).toBeInTheDocument();
  act(() => type("b"));
  await act(async () => { held[1]!.reject(new Error(STALLED)); });
  expect(screen.getAllByText(LINE)).toHaveLength(1);
  expect(useFlash.getState().text).toBeNull();
  act(() => type("c"));
  await act(async () => { held[2]!.resolve(); });
  await waitFor(() => expect(screen.queryByText(LINE)).not.toBeInTheDocument());
});

// S-RS-3, S-TM-3: the exit banner already says why keys go nowhere
test("a_write_to_an_exited_pty_adds_no_line", async () => {
  const { api, type } = await show(local());
  const { held } = holdWrites(api);
  act(() => type("a"));
  await act(async () => { held[0]!.reject(new Error("[pty_exited] PTY exited: s1")); });
  expect(screen.queryByText(/Không gửi được phím tới terminal/)).not.toBeInTheDocument();
});

// S-RS-3, S-UB-12
test("copy_mode_exit_happens_before_the_keys", async () => {
  const { api, host, type } = await show(remote());
  const scroll = vi.spyOn(api, "sessionScroll");
  fireEvent.wheel(host, { deltaY: -100 });
  act(() => { frames.splice(0).forEach(f => f(0)); });
  await waitFor(() => expect(scroll).toHaveBeenCalledTimes(1));
  // the reply puts the view in copy mode
  await act(async () => { await scroll.mock.results[0]!.value; });
  const order: string[] = [];
  let leave = () => {};
  scroll.mockImplementationOnce((_id, op) => {
    order.push(`scroll ${op}`);
    return new Promise<ScrollState>(resolve => { leave = () => resolve({ in_copy_mode: false, alternate: false }); });
  });
  vi.spyOn(api, "ptyWrite").mockImplementation(async (_id, data) => { order.push(`write ${data}`); });
  act(() => { type("a"); type("b"); });
  expect(order).toEqual(["scroll exit"]);
  await act(async () => { leave(); });
  await waitFor(() => expect(order).toEqual(["scroll exit", "write a", "write b"]));
});
