// S-RS-5: the view tells the core how much of its output xterm has parsed, so a program that prints faster than the
// window can draw waits instead of piling output up in the window.
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import LegacyApp from "../../app/App";
import type { PtyAttach } from "../../bindings/PtyAttach";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import App from "../../next/App";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { TerminalView } from "./TerminalView";

// As in TerminalView.test.tsx: vi.mock is hoisted above every import, so the mock is made with vi.hoisted.
const term = vi.hoisted(() => ({
  open: vi.fn(),
  write: vi.fn(),
  dispose: vi.fn(),
  loadAddon: vi.fn(),
  onData: vi.fn(),
  onSelectionChange: vi.fn(),
  getSelection: vi.fn(() => ""),
  attachCustomKeyEventHandler: vi.fn(),
  focus: vi.fn(),
  reset: vi.fn(), clearTextureAtlas: vi.fn(),
  paste: vi.fn(),
  options: {},
  registerLinkProvider: () => ({ dispose() {} }), parser: { registerOscHandler: vi.fn(() => ({ dispose: vi.fn() })), registerCsiHandler: vi.fn(() => ({ dispose: vi.fn() })) },
  onBell: vi.fn(() => ({ dispose: vi.fn() })),
  cols: 80,
  rows: 24,
}));
const fit = vi.hoisted(() => ({ fit: vi.fn() }));
vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(
    vi.fn(function () {
      return term;
    }),
    { strings: { promptLabel: "Terminal input", tooMuchOutput: "Too much output to announce" } },
  ),
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: vi.fn(function () {
    return fit;
  }),
}));

/** xterm's "parsed" callbacks, in the order of their writes: a test runs them when it says xterm got that far. */
let parsing: Array<() => void> = [];
const parseAll = () => act(() => { for (const done of parsing.splice(0)) done(); });

beforeEach(() => {
  vi.clearAllMocks();
  parsing = [];
  term.write.mockImplementation((_data: string, done?: () => void) => { if (done) parsing.push(done); });
  term.cols = 80;
  term.rows = 24;
  term.options = {};
  fit.fit.mockImplementation(() => Object.assign(term, { cols: 120, rows: 30 }));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  setLanguage("en");
});

const GREETING = "fake shell\r\n> ".length;

/** A terminal view on the fake, with the open's output callback and, once it came, its answer. `answer` holds it back. */
async function openedView(answer: Promise<void> = Promise.resolve()) {
  const api = new FakeApi();
  const answers: PtyAttach[] = [];
  const open = api.ptyOpen.bind(api);
  vi.spyOn(api, "ptyOpen").mockImplementation(async (...args) => {
    const attached = await open(...args);
    await answer;
    answers.push(attached);
    return attached;
  });
  renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "terminal" })} />, api);
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  const output = api.calls.find(c => c.name === "ptyOpen")!.args[3] as (data: string) => void;
  return { api, answers, output: (data: string) => act(() => output(data)) };
}

const acks = (api: FakeApi) => api.calls.filter(c => c.name === "ptyAck").map(c => c.args);

// S-RS-5
test("acks_after_64k_parsed_or_1s", async () => {
  const { api, answers, output } = await openedView();
  await waitFor(() => expect(answers).toHaveLength(1));
  const subscription = answers[0]!.subscription!;
  vi.useFakeTimers();
  try {
    // the greeting the open gave, parsed: told 1 s after the last parse, as nothing more came
    parseAll();
    vi.advanceTimersByTime(999);
    expect(acks(api)).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(acks(api)).toEqual([["s1", subscription, GREETING]]);
    // 64 KiB parsed is told at once, and only what was parsed
    output("x".repeat(40_000));
    output("y".repeat(30_000));
    output("z".repeat(10));
    act(() => parsing.shift()!());
    expect(acks(api)).toHaveLength(1);
    act(() => parsing.shift()!());
    expect(acks(api)).toEqual([["s1", subscription, GREETING], ["s1", subscription, 70_000]]);
    // the rest when its second is up; then nothing is owed and nothing more is said
    parseAll();
    vi.advanceTimersByTime(1_000);
    expect(acks(api).at(-1)).toEqual(["s1", subscription, 10]);
    vi.advanceTimersByTime(10_000);
    expect(acks(api)).toHaveLength(3);
  } finally {
    vi.useRealTimers();
  }
});

// S-RS-5
test("never_acks_before_xterm_parsed", async () => {
  const { api, answers, output } = await openedView();
  await waitFor(() => expect(answers).toHaveLength(1));
  const subscription = answers[0]!.subscription!;
  vi.useFakeTimers();
  try {
    // more than 64 KiB has come, none of it parsed: nothing is told, however long it takes
    output("x".repeat(100_000));
    vi.advanceTimersByTime(10_000);
    expect(acks(api)).toEqual([]);
    // parsed: the greeting and the chunk are told together, at once
    parseAll();
    expect(acks(api)).toEqual([["s1", subscription, GREETING + 100_000]]);
  } finally {
    vi.useRealTimers();
  }
});

// S-RS-5: the backlog comes before the open's answer, so xterm can parse it before the view knows its subscription
test("parsed_before_the_answer_is_acked_after_it", async () => {
  let answer!: () => void;
  const { api, answers } = await openedView(new Promise<void>(resolve => { answer = resolve; }));
  parseAll();
  await new Promise(resolve => setTimeout(resolve, 1_100));
  expect(acks(api)).toEqual([]);
  await act(async () => answer());
  await waitFor(() => expect(answers).toHaveLength(1));
  await waitFor(() => expect(acks(api)).toEqual([["s1", answers[0]!.subscription, GREETING]]));
});

async function openedShell(ShellApp = LegacyApp) {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  await api.tabsOpen({ session_id: "s-a1", kind: "session", target: null });
  const { tabs } = await api.tabsOpen({ session_id: "s-a1", kind: "terminal", target: null });
  const id = tabs.at(-1)!.id;
  const open = vi.spyOn(api, "termOpen");
  const write = vi.spyOn(api, "termWrite");
  const { container } = renderWithApi(<ShellApp />, api);
  const tab = await screen.findByRole("tab", { name: "Terminal 1" });
  await waitFor(() => expect(open).toHaveBeenCalledWith(id, expect.any(Number), expect.any(Number), expect.any(Function)));
  const key = (key: string, init?: KeyboardEventInit) => term.attachCustomKeyEventHandler.mock.calls.at(-1)![0](
    new KeyboardEvent("keydown", { ...init, key }),
  );
  const input = (data: string) => term.onData.mock.calls.at(-1)![0](data);
  const paste = (text: string, data: string) => {
    const host = container.querySelector(".term-host")!;
    host.addEventListener("paste", () => input(data), { once: true });
    fireEvent.paste(host, { clipboardData: { getData: () => text } });
  };
  const end = (code: number) => act(async () => api.emit("term-ended", { tab_id: id, code }));
  return { tab, id, open, write, key, input, paste, end };
}

test("m33_rejected_input_keeps_exit_tab", async () => {
  const { tab, id, write, key, input, end } = await openedShell();
  write.mockRejectedValueOnce(new Error("[pty_input_failed] PTY input failed"));
  await act(async () => { if (key("x")) input("x"); });
  expect(write).toHaveBeenCalledExactlyOnceWith(id, "x");
  await end(7);
  expect(tab).toBeInTheDocument();
  expect(screen.getByText("The shell ended with exit code 7. Its output is kept.")).toBeVisible();
});

test("m33_acknowledged_cursor_reply_keeps_exit_tab", async () => {
  const { tab, id, write, key, input, end } = await openedShell();
  const reply = "\x1b[1;1R";
  await act(async () => input(reply));
  expect(write).toHaveBeenCalledExactlyOnceWith(id, reply);
  await act(async () => {
    key("x");
    await Promise.resolve();
    input("\x1b[I");
  });
  expect(write.mock.calls).toEqual([[id, reply], [id, "\x1b[I"]]);
  await end(7);
  expect(tab).toBeInTheDocument();
  expect(screen.getByText("The shell ended with exit code 7. Its output is kept.")).toBeVisible();
});

test("m33_acknowledged_paste_closes_exit_tab", async () => {
  const { tab, id, write, key, input, paste, end } = await openedShell(App);
  let acknowledge!: () => void;
  write.mockImplementationOnce(() => new Promise<void>(resolve => { acknowledge = resolve; }));
  const reply = "\x1b[1;1R";
  const bracketed = "\x1b[200~printf hello\x1b[201~";
  act(() => {
    input(reply);
    input("\x1b[I");
    expect(key("v", { ctrlKey: true })).toBe(false);
    paste("printf hello", bracketed);
    input("\x1b[O");
  });
  expect(write).toHaveBeenCalledExactlyOnceWith(id, reply);
  await act(async () => acknowledge());
  expect(write.mock.calls).toEqual([[id, reply], [id, "\x1b[I" + bracketed + "\x1b[O"]]);
  await end(0);
  await waitFor(() => expect(tab).not.toBeInTheDocument());
});

test("m33_navigation_modifiers_and_empty_data_keep_exit_tab", async () => {
  const { tab, id, write, key, input, paste, end } = await openedShell();
  await act(async () => {
    key("Shift");
    key("ArrowLeft");
    key("Tab", { ctrlKey: true });
    input("");
  });
  expect(write).not.toHaveBeenCalled();
  await act(async () => { if (key("ArrowLeft")) input("\x1b[D"); });
  await act(async () => paste("", "\x1b[200~\x1b[201~"));
  expect(write.mock.calls).toEqual([[id, "\x1b[D"], [id, "\x1b[200~\x1b[201~"]]);
  await end(7);
  expect(tab).toBeInTheDocument();
  expect(screen.getByText("The shell ended with exit code 7. Its output is kept.")).toBeVisible();
});

test("m33_late_ack_keeps_exit_tab_and_does_not_mark_restarted_shell", async () => {
  const { tab, id, open, write, key, input, end } = await openedShell();
  let acknowledge!: () => void;
  write.mockImplementationOnce(() => new Promise<void>(resolve => { acknowledge = resolve; }));
  act(() => { if (key("o")) input("o"); if (key("q")) input("q"); });
  expect(write).toHaveBeenCalledExactlyOnceWith(id, "o");

  await end(7);
  expect(tab).toBeInTheDocument();
  expect(screen.getByText("The shell ended with exit code 7. Its output is kept.")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Restart" }));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(2));
  await act(async () => acknowledge());
  expect(write).toHaveBeenCalledExactlyOnceWith(id, "o");

  await end(8);
  expect(tab).toBeInTheDocument();
  expect(screen.getByText("The shell ended with exit code 8. Its output is kept.")).toBeVisible();
});

test("m33_failed_copy_mode_exit_still_sends_agent_input_once", async () => {
  const api = new FakeApi();
  const session = mkSession({
    id: "s1", mode: "terminal", state: "working", host_id: "ssh:box", worktree: mkWorktree(),
  });
  const scroll = vi.spyOn(api, "sessionScroll")
    .mockResolvedValueOnce({ in_copy_mode: true, alternate: false })
    .mockRejectedValueOnce(new Error("copy mode exit failed"));
  const write = vi.spyOn(api, "ptyWrite").mockResolvedValue(undefined);
  const { container } = renderWithApi(<TerminalView session={session} />, api);
  await waitFor(() => expect(api.calls.some(call => call.name === "ptyOpen")).toBe(true));
  fireEvent.wheel(container.querySelector(".term-host")!, { deltaY: -100 });
  await waitFor(() => expect(scroll).toHaveBeenCalledWith("s1", "up", expect.any(Number)));
  await act(async () => { await scroll.mock.results[0]!.value; });
  await act(async () => term.onData.mock.calls.at(-1)![0]("x"));
  expect(scroll).toHaveBeenLastCalledWith("s1", "exit", 1);
  expect(write).toHaveBeenCalledExactlyOnceWith("s1", "x");
});
