import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TerminalView } from "./TerminalView";

// vi.mock is hoisted above every import and const, so the mock object must be created with vi.hoisted.
// The constructors are `function`s: Vitest 5 refuses `new` on an arrow-function mock.
const term = vi.hoisted(() => ({
  open: vi.fn(),
  write: vi.fn(),
  dispose: vi.fn(),
  loadAddon: vi.fn(),
  onData: vi.fn(),
  onSelectionChange: vi.fn(),
  getSelection: vi.fn(() => "sel"),
  attachCustomKeyEventHandler: vi.fn(),
  focus: vi.fn(),
  reset: vi.fn(),
  cols: 80,
  rows: 24,
}));
const fit = vi.hoisted(() => ({ fit: vi.fn() }));
vi.mock("@xterm/xterm", () => ({
  Terminal: vi.fn(function () {
    return term;
  }),
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: vi.fn(function () {
    return fit;
  }),
}));

/** The size `fit()` gives the terminal (the mock has no layout to measure). */
let fitted = { cols: 120, rows: 30 };
/** The callback the component gave the ResizeObserver: a test calls it to say the container changed size. */
let resized: () => void = () => {};

beforeEach(() => {
  vi.clearAllMocks();
  term.cols = 80;
  term.rows = 24;
  fitted = { cols: 120, rows: 30 };
  fit.fit.mockImplementation(() => Object.assign(term, fitted));
  resized = () => {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(cb: () => void) {
        resized = cb;
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  setLanguage("en");
});

const terminalSession = (partial: Partial<Session> = {}) => mkSession({ id: "s1", mode: "terminal", ...partial });
const exitItem = (seq: number, code: number | null): TranscriptItem => ({ seq, at: "t", event: { type: "exited", code } });
/** The handler the component gave `attachCustomKeyEventHandler`. */
const keyHandler = () => term.attachCustomKeyEventHandler.mock.calls[0]![0] as (e: object) => boolean;

// S-TM-1
test("mount opens pty with fitted size and writes output", async () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  // 120 × 30 is what fit() made of the 80 × 24 the terminal started with: the pty is opened after the fit
  await waitFor(() => expect(api.calls.find(c => c.name === "ptyOpen")?.args.slice(0, 3)).toEqual(["s1", 120, 30]));
  await waitFor(() => expect(term.write).toHaveBeenCalledWith(expect.stringContaining("fake shell")));
  expect(term.open).toHaveBeenCalled();
  // focused, so typing works without a click
  expect(term.focus).toHaveBeenCalled();
});

// S-TM-1
test("the terminal has 10 000 lines of scrollback, the app's monospace font and the theme tokens", async () => {
  document.documentElement.style.setProperty("--term", "#112233");
  document.documentElement.style.setProperty("--termtext", "#aabbcc");
  const { Terminal } = await import("@xterm/xterm");
  renderWithApi(<TerminalView session={terminalSession()} />);
  document.documentElement.style.removeProperty("--term");
  document.documentElement.style.removeProperty("--termtext");
  expect(Terminal).toHaveBeenCalledWith(
    expect.objectContaining({
      scrollback: 10000,
      fontFamily: "Cascadia Mono, Consolas, monospace",
      theme: expect.objectContaining({ background: "#112233", foreground: "#aabbcc" }),
    }),
  );
});

test("typing goes to ptyWrite", async () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  await waitFor(() => expect(term.onData).toHaveBeenCalled());
  term.onData.mock.calls[0]![0]("a");
  expect(api.calls.at(-1)).toMatchObject({ name: "ptyWrite", args: ["s1", "a"] });
});

// S-TM-1
test("copy on select", async () => {
  renderWithApi(<TerminalView session={terminalSession()} />);
  // user-event puts its own clipboard on `navigator` when `renderWithApi` sets it up, so the spy comes after
  const write = vi.spyOn(navigator.clipboard, "writeText");
  await waitFor(() => expect(term.onSelectionChange).toHaveBeenCalled());
  term.onSelectionChange.mock.calls[0]![0]();
  expect(write).toHaveBeenCalledWith("sel");
  write.mockClear();
  // an empty selection (the click that clears it) must not wipe the clipboard
  term.getSelection.mockReturnValueOnce("");
  term.onSelectionChange.mock.calls[0]![0]();
  expect(write).not.toHaveBeenCalled();
});

test("Ctrl+V pastes: the key is left to the browser's paste event, which xterm turns into typing", async () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  const read = vi.spyOn(navigator.clipboard, "readText");
  await waitFor(() => expect(term.attachCustomKeyEventHandler).toHaveBeenCalled());
  const preventDefault = vi.fn();
  // false: xterm does not take the key (it would send ^V), and nothing here cancels the browser's paste
  expect(keyHandler()({ type: "keydown", key: "v", ctrlKey: true, preventDefault })).toBe(false);
  expect(keyHandler()({ type: "keydown", key: "V", ctrlKey: true, shiftKey: true, preventDefault })).toBe(false);
  expect(preventDefault).not.toHaveBeenCalled();
  // every other key, and Ctrl+V on key-up, stays xterm's
  const others = [
    { type: "keydown", key: "c", ctrlKey: true },
    { type: "keyup", key: "v", ctrlKey: true },
    { type: "keydown", key: "v", ctrlKey: false },
    { type: "keydown", key: "a", ctrlKey: false },
  ];
  for (const e of others) expect(keyHandler()({ ...e, preventDefault })).toBe(true);
  // the app never reads the clipboard itself: in WebView2 that waits for a permission prompt
  expect(read).not.toHaveBeenCalled();
  expect(api.calls.some(c => c.name === "ptyWrite")).toBe(false);
});

// S-TM-3
test("exited_banner_and_restart", async () => {
  const { api, user } = renderWithApi(<TerminalView session={terminalSession({ state: "exited" })} />);
  // `renderWithApi` resets the stores, so the transcript is loaded after it, as opening the session does
  act(() => useTranscript.getState().load("s1", [exitItem(1, 1)]));
  expect(await screen.findByText("Process exited (code 1)")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Restart" }));
  expect(api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(2);
  // a restarted shell starts on a clean screen, whatever modes the dead program left switched on, and takes the keys
  expect(term.reset).toHaveBeenCalled();
  expect(term.focus).toHaveBeenCalledTimes(2);
  expect(screen.queryByText(/Process exited/)).toBeNull();
  // it dies again at once: that is a new exit, so the banner comes back
  act(() => useTranscript.getState().append("s1", exitItem(2, 3)));
  expect(await screen.findByText("Process exited (code 3)")).toBeInTheDocument();
});

// S-TM-3
test("the banner speaks the interface language and leaves out a code that does not exist", async () => {
  setLanguage("vi");
  renderWithApi(<TerminalView session={terminalSession({ state: "error" })} />);
  act(() => useTranscript.getState().load("s1", [exitItem(1, 2)]));
  expect(await screen.findByText("Tiến trình đã thoát (mã 2)")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Khởi động lại" })).toBeInTheDocument();
  act(() => useTranscript.getState().load("s1", [exitItem(1, null)]));
  expect(await screen.findByText("Tiến trình đã thoát")).toBeInTheDocument();
});

test("no banner while the process runs, even though an old exit item is in the transcript", () => {
  renderWithApi(<TerminalView session={terminalSession({ state: "working" })} />);
  act(() => useTranscript.getState().load("s1", [exitItem(1, 1)]));
  expect(screen.queryByText(/Process exited/)).toBeNull();
});

test("no banner for an exited session that has no exit item", () => {
  renderWithApi(<TerminalView session={terminalSession({ state: "exited" })} />);
  expect(screen.queryByText(/Process exited/)).toBeNull();
});

// S-TM-2 (no UI shows a chat session's shell since 17/11/2026; the core still opens one, and its end is never the agent's)
test("a chat session's plain shell never shows the agent's exit as the shell's", () => {
  renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "chat", state: "error" })} />);
  act(() => useTranscript.getState().load("s1", [exitItem(1, 3)]));
  expect(screen.queryByText(/Process exited/)).toBeNull();
  expect(screen.queryByRole("button", { name: "Restart" })).toBeNull();
});

test("unmount disposes the terminal", () => {
  const { unmount } = renderWithApi(<TerminalView session={terminalSession()} />);
  unmount();
  expect(term.dispose).toHaveBeenCalled();
});

test("output that arrives after unmount is dropped", async () => {
  const { api, unmount } = renderWithApi(<TerminalView session={terminalSession()} />);
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  const onData = api.calls.find(c => c.name === "ptyOpen")!.args[3] as (data: string) => void;
  unmount();
  term.write.mockClear();
  onData("late");
  expect(term.write).not.toHaveBeenCalled();
});

test("a resize refits at once and tells the pty once, after 100 ms", async () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  const resizes = () => api.calls.filter(c => c.name === "ptyResize");
  fit.fit.mockClear();
  fitted = { cols: 100, rows: 40 };
  vi.useFakeTimers();
  try {
    resized();
    vi.advanceTimersByTime(60);
    resized();
    resized();
    // every notification refits, none of them has told the pty yet
    expect(fit.fit).toHaveBeenCalledTimes(3);
    expect(resizes()).toHaveLength(0);
    vi.advanceTimersByTime(99);
    expect(resizes()).toHaveLength(0);
    vi.advanceTimersByTime(1);
    expect(resizes()).toHaveLength(1);
    expect(resizes()[0]!.args).toEqual(["s1", 100, 40]);
    vi.advanceTimersByTime(1000);
    expect(resizes()).toHaveLength(1);
  } finally {
    vi.useRealTimers();
  }
});

test("a pty that cannot start is flashed", async () => {
  const api = new FakeApi();
  api.failNext("ptyOpen", "The system cannot find the file specified.");
  renderWithApi(<TerminalView session={terminalSession()} />, api);
  await waitFor(() => expect(useFlash.getState().text).toBe("The system cannot find the file specified."));
});

test("a write or a resize to a pty that has exited is not an error to show", async () => {
  const api = new FakeApi();
  renderWithApi(<TerminalView session={terminalSession()} />, api);
  api.failNext("ptyWrite", "PTY exited: s1");
  api.failNext("ptyResize", "PTY exited: s1");
  await waitFor(() => expect(term.onData).toHaveBeenCalled());
  term.onData.mock.calls[0]![0]("a");
  resized();
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyResize")).toBe(true));
  // an unhandled rejection would fail the run; give it a moment to surface
  await new Promise(r => setTimeout(r, 20));
  expect(useFlash.getState().text).toBeNull();
});
