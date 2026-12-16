// S-RS-5: the view tells the core how much of its output xterm has parsed, so a program that prints faster than the
// window can draw waits instead of piling output up in the window.
import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { PtyAttach } from "../../bindings/PtyAttach";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { mkSession } from "../../test/factories";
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

async function openedShell() {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  await api.tabsOpen({ session_id: "s-a1", kind: "session", target: null });
  const { tabs } = await api.tabsOpen({ session_id: "s-a1", kind: "terminal", target: null });
  const id = tabs.at(-1)!.id;
  const open = vi.spyOn(api, "termOpen");
  const write = vi.spyOn(api, "termWrite");
  renderWithApi(<App />, api);
  const tab = await screen.findByRole("tab", { name: "Terminal 1" });
  await waitFor(() => expect(open).toHaveBeenCalledWith(id, expect.any(Number), expect.any(Number), expect.any(Function)));
  const key = (key: string, init?: KeyboardEventInit) => term.attachCustomKeyEventHandler.mock.calls.at(-1)![0](
    new KeyboardEvent("keydown", { ...init, key }),
  );
  const input = (data: string) => term.onData.mock.calls.at(-1)![0](data);
  const end = (code: number) => act(async () => api.emit("term-ended", { tab_id: id, code }));
  return { tab, id, open, write, key, input, end };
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
