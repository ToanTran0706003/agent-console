import { act, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { HostViewEvent } from "../../bindings/HostViewEvent";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { TerminalView } from "./TerminalView";

const term = vi.hoisted(() => ({
  open: vi.fn(), write: vi.fn(), dispose: vi.fn(), loadAddon: vi.fn(),
  onData: vi.fn(), onSelectionChange: vi.fn(), getSelection: vi.fn(() => ""),
  attachCustomKeyEventHandler: vi.fn(), focus: vi.fn(), reset: vi.fn(),
  clearTextureAtlas: vi.fn(), paste: vi.fn(), options: {},
  registerLinkProvider: () => ({ dispose() {} }),
  parser: { registerOscHandler: vi.fn(() => ({ dispose: vi.fn() })), registerCsiHandler: vi.fn(() => ({ dispose: vi.fn() })) },
  onBell: vi.fn(() => ({ dispose: vi.fn() })), cols: 80, rows: 24,
}));
vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(vi.fn(function () { return term; }), { strings: {} }),
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: vi.fn(function () { return { fit: vi.fn() }; }),
}));

let parsing: Array<() => void>;
let raw: number[][];
const parse = () => act(() => { for (const done of parsing.splice(0)) done(); });
const session = mkSession({ id: "s1", mode: "terminal", state: "working" });
type EventBody = HostViewEvent extends infer E ? E extends HostViewEvent ? Omit<E, "terminal" | "subscription"> : never : never;

beforeEach(() => {
  vi.clearAllMocks();
  raw = [];
  parsing = [];
  term.write.mockImplementation((data: string | Uint8Array, done?: () => void) => {
    if (data instanceof Uint8Array) {
      raw.push([...data]);
      if (done) parsing.push(done);
    } else if (done) {
      if (parsing.length) parsing.push(done);
      else done();
    }
  });
  term.options = {};
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  setLanguage("en");
});

function fixture() {
  let terminal = "terminal-one";
  let hold: Promise<void> | undefined;
  const api = new FakeApi();
  const ptyList = vi.spyOn(api, "ptyList").mockResolvedValue([{
    id: session.id, pid: 10, title: null, started_at: "", hosted: true, history_error: false, unjobbed: false,
  }]);
  const views: Array<{ terminal: string; subscription: string; send(event: EventBody): void }> = [];
  const open = vi.fn(async (_key: string, fromSeq: string, _cols: number, _rows: number, onData: (event: HostViewEvent) => void) => {
    const subscription = String(views.length + 1);
    const identity = { terminal, subscription };
    const view = { ...identity, send: (event: EventBody) => act(() => onData({ ...event, ...identity })) };
    views.push(view);
    if (fromSeq === "0") {
      view.send({ type: "snapshot_begin", from_seq: "1", to_seq: "0", bytes: 0 });
      view.send({ type: "snapshot_end", to_seq: "0" });
    }
    await hold;
    return identity;
  });
  const ack = vi.fn(async () => {});
  const detach = vi.fn(async () => {});
  Object.assign(api, { hostViewOpen: open, hostViewAck: ack, hostViewDetach: detach });
  return {
    open, ack, detach, views, mount: (visibleSession = session) => renderWithApi(<TerminalView session={visibleSession} />, api),
    resync: () => act(() => api.emit("window-resync", null)),
    lose: (view: { terminal: string; subscription: string }) => act(() => api.emit("pty-lost", { key: session.id, ...view })),
    disconnect: () => ptyList.mockResolvedValue([]),
    replace: () => { terminal = "terminal-two"; },
    hold: (answer: Promise<void>) => { hold = answer; },
  };
}

test("m34_view_reconnect_uses_parsed_seq", async () => {
  const f = fixture();
  f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  expect(f.open.mock.calls[0]![1]).toBe("0");
  f.views[0]!.send({ type: "output", seq: "3", bytes: [97, 98, 99] });
  expect(f.ack).not.toHaveBeenCalled();
  parse();
  expect(f.ack).toHaveBeenLastCalledWith("s1", "1", "3");
  f.resync();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(2));
  expect(f.open.mock.calls[1]![1]).toBe("4");
  f.views[1]!.send({ type: "output", seq: "3", bytes: [97, 98, 99] });
  f.views[1]!.send({ type: "output", seq: "6", bytes: [99, 100, 101, 102] });
  parse();
  expect(raw.flat()).toEqual([97, 98, 99, 100, 101, 102]);
  expect(f.ack).toHaveBeenLastCalledWith("s1", "2", "6");
});

test("m34_new_view_requires_snapshot", async () => {
  const f = fixture();
  const first = f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  f.views[0]!.send({ type: "output", seq: "1", bytes: [97] });
  parse();
  first.unmount();
  expect(f.detach).toHaveBeenCalledWith("s1", "1");
  f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(2));
  expect(f.open.mock.calls[1]![1]).toBe("0");
  f.views[1]!.send({ type: "output", seq: "1", bytes: [97] });
  parse();
  f.replace();
  f.resync();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(4));
  expect(f.open.mock.calls.map(call => call[1])).toEqual(["0", "0", "2", "0"]);
  expect(f.detach).toHaveBeenCalledWith("s1", "3");
  expect(term.reset).toHaveBeenCalledTimes(3);
});

test("m34_view_gap_and_utf8", async () => {
  const f = fixture();
  let release!: () => void;
  f.hold(new Promise<void>(resolve => { release = resolve; }));
  f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  await act(async () => release());
  term.reset.mockClear();
  f.views[0]!.send({ type: "output", seq: "1", bytes: [0xc3] });
  f.views[0]!.send({ type: "output", seq: "2", bytes: [0xa9] });
  parse();
  const decoder = new TextDecoder();
  expect(raw.map(data => decoder.decode(Uint8Array.from(data), { stream: true })).join("")).toBe("é");
  f.views[0]!.send({ type: "data_gap", from_seq: "3", to_seq: "9007199254740992" });
  f.views[0]!.send({ type: "snapshot_begin", from_seq: "9007199254740993", to_seq: "9007199254740993", bytes: 1 });
  f.views[0]!.send({ type: "snapshot_chunk", seq: "9007199254740993", bytes: [65] });
  f.views[0]!.send({ type: "snapshot_end", to_seq: "9007199254740993" });
  expect(f.ack).toHaveBeenLastCalledWith("s1", "1", "2");
  parse();
  expect(term.reset).toHaveBeenCalledTimes(1);
  expect(f.ack).toHaveBeenLastCalledWith("s1", "1", "9007199254740993");
  f.resync();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(2));
  expect(f.open.mock.calls[1]![1]).toBe("9007199254740994");
  f.lose(f.views[0]!);
  f.views[0]!.send({ type: "output", seq: "9007199254740994", bytes: [90] });
  f.views[1]!.send({ type: "output", seq: "9007199254740994", bytes: [66] });
  parse();
  expect(raw.flat()).toEqual([0xc3, 0xa9, 65, 66]);
  expect(f.ack).toHaveBeenLastCalledWith("s1", "2", "9007199254740994");
  expect(f.detach).not.toHaveBeenCalledWith("s1", "2");
  expect(f.open).toHaveBeenCalledTimes(2);
});

test("hiding detaches a late subscription and discards an incomplete snapshot", async () => {
  const f = fixture();
  let release!: () => void;
  f.hold(new Promise<void>(resolve => { release = resolve; }));
  const view = f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  view.rerender(<TerminalView session={session} hidden />);
  await act(async () => release());
  expect(f.detach).toHaveBeenCalledWith("s1", "1");
  expect(term.reset).not.toHaveBeenCalled();
  view.rerender(<TerminalView session={session} />);
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(2));
  expect(f.open.mock.calls[1]![1]).toBe("0");
  f.views[1]!.send({ type: "data_gap", from_seq: "1", to_seq: "1" });
  f.views[1]!.send({ type: "snapshot_begin", from_seq: "2", to_seq: "3", bytes: 2 });
  f.views[1]!.send({ type: "snapshot_chunk", seq: "2", bytes: [65] });
  view.rerender(<TerminalView session={session} hidden />);
  parse();
  expect(f.ack).not.toHaveBeenCalled();
  view.rerender(<TerminalView session={session} />);
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(3));
  expect(f.open.mock.calls[2]![1]).toBe("0");
});

test("reopening a missing hosted view uses the attach-only route", async () => {
  const f = fixture();
  const view = f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  f.disconnect();
  f.lose(f.views[0]!);
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(2));
  expect(view.api.calls.some(call => call.name === "ptyOpen")).toBe(false);
});

test("a recovered terminal accepts manual input once its snapshot has loaded", async () => {
  const f = fixture();
  let release!: () => void;
  f.hold(new Promise<void>(resolve => { release = resolve; }));
  const view = f.mount({ ...session, state: "disconnected" });
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  const type = term.onData.mock.calls[0]![0] as (value: string) => void;
  expect(term.options).toMatchObject({ disableStdin: true });
  type("\x1b[1;1R");
  expect(view.api.calls.some(call => call.name === "ptyWrite")).toBe(false);
  await act(async () => release());
  expect(term.options).toMatchObject({ disableStdin: false });
  act(() => type("x"));
  expect(view.api.calls.find(call => call.name === "ptyWrite")?.args).toEqual(["s1", "x"]);
});

test("exit leaves the last snapshot on screen while queued writes drain", async () => {
  const f = fixture();
  f.mount();
  await waitFor(() => expect(f.open).toHaveBeenCalledTimes(1));
  const view = f.views[0]!;
  view.send({ type: "data_gap", from_seq: "1", to_seq: "1" });
  view.send({ type: "snapshot_begin", from_seq: "2", to_seq: "2", bytes: 1 });
  view.send({ type: "snapshot_chunk", seq: "2", bytes: [65] });
  view.send({ type: "snapshot_end", to_seq: "2" });
  view.send({ type: "exit", code: 0 });
  expect(f.detach).not.toHaveBeenCalled();
  parse();
  expect(raw).toEqual([[65]]);
  expect(f.detach).toHaveBeenCalledExactlyOnceWith("s1", "1");
});
