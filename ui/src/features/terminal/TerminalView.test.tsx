import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { beforeEach, expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TerminalView, stripCommonIndent } from "./TerminalView";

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
  clearTextureAtlas: vi.fn(),
  refresh: vi.fn(),
  paste: vi.fn(),
  options: {},
  parser: { registerOscHandler: vi.fn((_id: number, _handler: (data: string) => boolean) => ({ dispose: vi.fn() })), registerCsiHandler: vi.fn(() => ({ dispose: vi.fn() })) },
  onBell: vi.fn((_handler: () => void) => ({ dispose: vi.fn() })),
  cols: 80,
  rows: 24,
}));
const fit = vi.hoisted(() => ({ fit: vi.fn() }));
vi.mock("@xterm/xterm", () => ({
  // `strings` is static on the real class: the component names the input through it before `open`
  Terminal: Object.assign(
    vi.fn(function (options: object) {
      Object.assign(term.options, options);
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

/** The size `fit()` gives the terminal (the mock has no layout to measure). */
let fitted = { cols: 120, rows: 30 };
/** The callback the component gave the ResizeObserver: a test calls it to say the container changed size. */
let resized: () => void = () => {};

beforeEach(() => {
  vi.clearAllMocks();
  term.cols = 80;
  term.rows = 24;
  term.options = {};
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

// S-VI-17: the first mount must await the Vietnamese subset; a disposed mount must not clear the atlas.
test("terminal_redraws_after_bundled_font_loads", async () => {
  const originalFonts = Object.getOwnPropertyDescriptor(document, "fonts");
  let finish!: () => void;
  const load = vi.fn(() => new Promise<void>(resolve => { finish = resolve; }));
  Object.defineProperty(document, "fonts", { configurable: true, value: { load } });
  try {
    const first = renderWithApi(<TerminalView session={terminalSession()} />);
    await waitFor(() => expect(load).toHaveBeenCalledExactlyOnceWith('13px "JetBrains Mono"', "aĂẪ"));
    expect(term.clearTextureAtlas).not.toHaveBeenCalled();
    first.unmount();
    renderWithApi(<TerminalView session={terminalSession()} />);
    await act(async () => finish());
    await waitFor(() => expect(term.clearTextureAtlas).toHaveBeenCalledTimes(1));
    expect(load).toHaveBeenCalledTimes(1);
  } finally {
    if (originalFonts) Object.defineProperty(document, "fonts", originalFonts);
    else Reflect.deleteProperty(document, "fonts");
  }
});
// S-RS-18: the existing xterm mock exposes its writable options, as the GPU mock does.
test("root_style_change_without_colour_change_keeps_the_theme", async () => {
  renderWithApi(<TerminalView session={terminalSession()} />);
  await waitFor(() => expect(term.onData).toHaveBeenCalled());
  const recolour = vi.fn();
  const theme = (term.options as { theme: unknown }).theme;
  Object.defineProperty(term.options, "theme", { configurable: true, set: recolour, get: () => theme });
  document.documentElement.style.setProperty("--sidebar-w", "333px");
  await act(async () => {});
  expect(recolour).not.toHaveBeenCalled();
  document.documentElement.style.removeProperty("--sidebar-w");
});

// S-RS-18
test("theme_switch_still_recolours", async () => {
  renderWithApi(<TerminalView session={terminalSession()} />);
  await waitFor(() => expect(term.onData).toHaveBeenCalled());
  const recolour = vi.fn();
  const theme = (term.options as { theme: unknown }).theme;
  Object.defineProperty(term.options, "theme", { configurable: true, set: recolour, get: () => theme });
  document.documentElement.style.setProperty("--terminal-bg", "#123456");
  await act(async () => {});
  expect(recolour).toHaveBeenCalledWith(expect.objectContaining({ background: "#123456" }));
  document.documentElement.style.removeProperty("--terminal-bg");
});
/** The handler the component gave `attachCustomKeyEventHandler`. */
const keyHandler = () => term.attachCustomKeyEventHandler.mock.calls[0]![0] as (e: object) => boolean;

test("explicit wake rewatches the mounted terminal without opening on sleep", async () => {
  const remoteSession = (state: Session["state"] = "waiting_input") => terminalSession({
    state, host_id: "ssh:box", cwd: "/work/repo/wt",
    worktree: { id: "wt1", repo_id: "a-api", path: "/work/repo/wt", branch: "me/triton", base_ref: "main" },
  });
  const view = renderWithApi(<TerminalView session={remoteSession()} />);
  await waitFor(() => expect(view.api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(1));
  view.rerender(<TerminalView session={remoteSession("sleeping")} />);
  expect(view.api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(1);
  view.rerender(<TerminalView session={remoteSession("starting")} />);
  await waitFor(() => expect(view.api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(2));
  const opens = view.api.calls.filter(c => c.name === "ptyOpen");
  act(() => (opens[1]!.args[3] as (data: string) => void)("after wake"));
  expect(term.write).toHaveBeenCalledWith("after wake", expect.any(Function));
  view.rerender(<TerminalView session={remoteSession()} />);
  expect(view.api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(2);
});

// S-TM-1
test("mount opens pty with fitted size and writes output", async () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  // 120 × 30 is what fit() made of the 80 × 24 the terminal started with: the pty is opened after the fit
  await waitFor(() => expect(api.calls.find(c => c.name === "ptyOpen")?.args.slice(0, 3)).toEqual(["s1", 120, 30]));
  await waitFor(() => expect(term.write).toHaveBeenCalledWith(expect.stringContaining("fake shell"), expect.any(Function)));
  expect(term.open).toHaveBeenCalled();
  // focused, so typing works without a click
  expect(term.focus).toHaveBeenCalled();
});

// S-TM-1
test("the terminal has 10 000 lines of scrollback, the app's monospace font and the theme tokens", async () => {
  document.documentElement.style.setProperty("--terminal-bg", "#112233");
  document.documentElement.style.setProperty("--terminal-fg", "#aabbcc");
  const { Terminal } = await import("@xterm/xterm");
  renderWithApi(<TerminalView session={terminalSession()} />);
  document.documentElement.style.removeProperty("--terminal-bg");
  document.documentElement.style.removeProperty("--terminal-fg");
  expect(Terminal).toHaveBeenCalledWith(
    expect.objectContaining({
      scrollback: 10000,
      fontSize: 13,
      fontWeight: 400,
      fontWeightBold: 700,
      lineHeight: 1.2,
      cursorStyle: "block",
      cursorBlink: false,
      scrollSensitivity: 1,
      fastScrollSensitivity: 5,
      scrollOnUserInput: true,
      minimumContrastRatio: 3,
      fontFamily: '"JetBrains Mono", monospace',
      theme: expect.objectContaining({ background: "#112233", foreground: "#aabbcc", cursorAccent: "#000000" }),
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
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Something went wrong", detail: "The system cannot find the file specified." }));
});

// S-SE-3: the PTY cap's refusal speaks the interface language (the core's text is English; E2E_SETTINGS.md).
test("the terminal cap refusal is flashed in the interface language", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  api.failNext("ptyOpen", "[terminal_limit] Too many terminals open (limit 3). Close one or raise the limit in Settings.");
  renderWithApi(<TerminalView session={terminalSession()} />, api);
  await waitFor(() => expect(useFlash.getState().text).toBe("Đã mở quá nhiều terminal (giới hạn 3). Hãy đóng bớt hoặc tăng giới hạn trong Cài đặt."));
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

// S-SE-3
test("settings map to xterm and update the live instance without reopening the pty", async () => {
  const { Terminal } = await import("@xterm/xterm");
  const { api, container } = renderWithApi(<TerminalView session={terminalSession()} />);
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  const block = { ...SETTINGS_BLOCK_DEFAULTS.terminal, font_size: 18, font_family: "Consolas", font_weight: 500, font_weight_bold: 600,
    line_height: 1.5, cursor_style: "bar" as const, cursor_blink: true, scrollback: 25000, scroll_sensitivity: 2,
    fast_scroll_sensitivity: 8, scroll_on_input: false, word_separator: "/", min_contrast: 7,
    color_overrides: { background: "#123456" }, padding_x: 8, padding_y: 4 };
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: block }));
  await waitFor(() => expect(term.options).toMatchObject({ fontSize: 18, fontFamily: '"Consolas", "JetBrains Mono", monospace', fontWeight: 500, fontWeightBold: 600,
    lineHeight: 1.5, cursorStyle: "bar", cursorBlink: true, scrollback: 25000, scrollSensitivity: 2, fastScrollSensitivity: 8,
    scrollOnUserInput: false, wordSeparator: "/", minimumContrastRatio: 7, theme: expect.objectContaining({ background: "#123456" }) }));
  expect(Terminal).toHaveBeenCalledTimes(1);
  expect(api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(1);
  expect(container.querySelector(".term-host")).toHaveStyle({ margin: "4px 8px" });
});

// S-SE-3
test("copy-on-select off is live and prevents clipboard writes", async () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  const write = vi.spyOn(navigator.clipboard, "writeText");
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, copy_on_select: false } }));
  term.onSelectionChange.mock.calls[0]![0]();
  expect(write).not.toHaveBeenCalled();
});

// S-SE-3
test("pointer paste and OSC 52 follow live flags; Ctrl V remains browser-owned", async () => {
  const { api, container } = renderWithApi(<TerminalView session={terminalSession()} />);
  const read = vi.spyOn(navigator.clipboard, "readText").mockResolvedValue("paste me");
  const write = vi.spyOn(navigator.clipboard, "writeText");
  const host = container.querySelector(".term-host")!;
  fireEvent.contextMenu(host);
  await waitFor(() => expect(term.paste).toHaveBeenCalledWith("paste me"));
  term.paste.mockClear();
  read.mockClear();
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, right_click_paste: false, middle_click_paste: false, allow_osc52: false } }));
  fireEvent.contextMenu(host);
  fireEvent(host, new MouseEvent("auxclick", { button: 1, bubbles: true }));
  expect(read).not.toHaveBeenCalled();
  const osc = term.parser.registerOscHandler.mock.calls[0]![1] as (text: string) => boolean;
  expect(osc("c;aGVsbG8=")).toBe(true);
  expect(write).not.toHaveBeenCalled();
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, middle_click_paste: true } }));
  term.onSelectionChange.mock.calls[0]![0]();
  fireEvent(host, new MouseEvent("auxclick", { button: 1, bubbles: true }));
  expect(term.paste).toHaveBeenCalledWith("sel");
  expect(read).not.toHaveBeenCalled();
  expect(osc("c;aGVsbG8=")).toBe(true);
  expect(write).toHaveBeenCalledWith("hello");
  write.mockClear();
  expect(osc("c;?")).toBe(true);
  expect(osc("c;not base64!")).toBe(true);
  expect(write).not.toHaveBeenCalled();
});

// S-SE-3 (terminal.5/5a/5b)
test("automatic contrast follows the live theme; Off and Custom retain their values", async () => {
  document.documentElement.dataset.theme = "dark";
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  expect(Terminal).toHaveBeenCalledWith(expect.objectContaining({ minimumContrastRatio: 3 }));
  document.documentElement.dataset.theme = "light";
  await waitFor(() => expect(term.options).toMatchObject({ minimumContrastRatio: 4.5 }));
  for (const value of [1, 7, null]) {
    act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, min_contrast: value } }));
    await waitFor(() => expect(term.options).toMatchObject({ minimumContrastRatio: value ?? 4.5 }));
    document.documentElement.dataset.theme = "dark";
    await waitFor(() => expect(term.options).toMatchObject({ minimumContrastRatio: value ?? 3 }));
    document.documentElement.dataset.theme = "light";
    await waitFor(() => expect(term.options).toMatchObject({ minimumContrastRatio: value ?? 4.5 }));
  }
  delete document.documentElement.dataset.theme;
});

// S-SE-3 (terminal.12): tabs are characters, not guessed display widths; blank lines do not set the indent.
test.each([
  ["  a  \n    b\t", "a  \n  b\t"],
  ["\ta\n\t\tb", "a\n\tb"],
  ["\ta\n  b", "\ta\n  b"],
  [" \ta\n \t b", "a\n b"],
  ["  a\n\n \n    b", "a\n\n\n  b"],
  ["a\n  b", "a\n  b"],
  ["  a\r\n    b\r\n", "a\r\n  b\r\n"],
  ["", ""],
  [" \n\t", " \n\t"],
])("copy removes only common left indent: %j", (input, output) => {
  expect(stripCommonIndent(input)).toBe(output);
});

// S-SE-3 (terminal.12 / input.1)
test("selection buffer survives clearing and remounting without copy-on-select or clipboard reads", async () => {
  const api = new FakeApi();
  api.seed.settings.terminal = { ...api.seed.settings.terminal, middle_click_paste: true, copy_on_select: false };
  const first = renderWithApi(<TerminalView session={terminalSession()} />, api);
  act(() => useSettings.getState().set(api.seed.settings));
  const read = vi.spyOn(navigator.clipboard, "readText");
  const write = vi.spyOn(navigator.clipboard, "writeText");
  term.getSelection.mockReturnValueOnce("  own\n    selection  ");
  term.onSelectionChange.mock.calls.at(-1)![0]();
  term.getSelection.mockReturnValueOnce("");
  term.onSelectionChange.mock.calls.at(-1)![0]();
  // Same app, another terminal: rerender without resetting the app stores.
  first.rerender(<TerminalView session={terminalSession({ id: "s2" })} />);
  fireEvent(first.container.querySelector(".term-host")!, new MouseEvent("auxclick", { button: 1, bubbles: true, cancelable: true }));
  expect(term.paste).toHaveBeenCalledWith("own\n  selection  ");
  expect(read).not.toHaveBeenCalled();
  expect(write).not.toHaveBeenCalled();
});

// S-SE-3 (terminal.12)
test("copy applies the gutter flag live and retains trailing blanks", () => {
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  const write = vi.spyOn(navigator.clipboard, "writeText");
  const selected = "  first  \n    second\t";
  term.getSelection.mockReturnValueOnce(selected);
  term.onSelectionChange.mock.calls[0]![0]();
  expect(write).toHaveBeenLastCalledWith("first  \n  second\t");
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, copy_trims_gutter: false } }));
  term.getSelection.mockReturnValueOnce(selected);
  term.onSelectionChange.mock.calls[0]![0]();
  expect(write).toHaveBeenLastCalledWith(selected);
});

// S-SE-3 (terminal.12)
test.each([
  { copyOnSelect: true, trimsGutter: true },
  { copyOnSelect: false, trimsGutter: true },
  { copyOnSelect: true, trimsGutter: false },
  { copyOnSelect: false, trimsGutter: false },
])("real copy respects live gutter and copy-on-select flags: %j", ({ copyOnSelect, trimsGutter }) => {
  const { api, container, unmount } = renderWithApi(<TerminalView session={terminalSession()} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: {
    ...api.seed.settings.terminal, copy_on_select: copyOnSelect, copy_trims_gutter: trimsGutter,
  } }));
  const host = container.querySelector(".term-host")!;
  const input = document.createElement("textarea");
  host.append(input);
  const selected = "  first  \r\n    second\t";
  const stripped = "first  \r\n  second\t";
  const write = vi.spyOn(navigator.clipboard, "writeText");
  term.getSelection.mockReturnValue(selected);
  term.onSelectionChange.mock.calls[0]![0]();
  if (copyOnSelect) expect(write).toHaveBeenLastCalledWith(trimsGutter ? stripped : selected);
  else expect(write).not.toHaveBeenCalled();

  // Model xterm's bubbling handler, which otherwise overwrites copy-on-select's stripped text.
  const setData = vi.fn();
  const xtermCopy = vi.fn((event: Event) => {
    (event as ClipboardEvent).clipboardData!.setData("text/plain", selected);
    event.preventDefault();
  });
  host.addEventListener("copy", xtermCopy);
  const copyEvent = () => {
    const event = new Event("copy", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "clipboardData", { value: { setData } });
    return event;
  };
  const event = copyEvent();
  fireEvent(input, event);
  expect(setData).toHaveBeenCalledExactlyOnceWith("text/plain", trimsGutter ? stripped : selected);
  expect(event.defaultPrevented).toBe(true);
  expect(xtermCopy).toHaveBeenCalledTimes(trimsGutter ? 0 : 1);

  // A detached terminal must no longer intercept copy events.
  unmount();
  setData.mockClear();
  xtermCopy.mockClear();
  fireEvent(input, copyEvent());
  expect(xtermCopy).toHaveBeenCalledOnce();
  expect(setData).toHaveBeenCalledExactlyOnceWith("text/plain", selected);
  term.getSelection.mockReturnValue("sel");
});

// S-SE-3 (terminal.12)
test("real copy without a terminal selection or clipboard data is left alone", () => {
  const { container } = renderWithApi(<TerminalView session={terminalSession()} />);
  const host = container.querySelector(".term-host")!;
  const next = vi.fn();
  host.addEventListener("copy", next);
  const setData = vi.fn();
  const empty = new Event("copy", { bubbles: true, cancelable: true });
  Object.defineProperty(empty, "clipboardData", { value: { setData } });
  term.getSelection.mockReturnValueOnce("");
  fireEvent(host, empty);
  expect(empty.defaultPrevented).toBe(false);
  expect(setData).not.toHaveBeenCalled();
  const unavailable = new Event("copy", { bubbles: true, cancelable: true });
  fireEvent(host, unavailable);
  expect(unavailable.defaultPrevented).toBe(false);
  expect(next).toHaveBeenCalledTimes(2);
});

// S-SE-3 (input.1)
test("middle-click with an empty private buffer never reads the clipboard", () => {
  const { api, container } = renderWithApi(<TerminalView session={terminalSession()} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, middle_click_paste: true } }));
  const read = vi.spyOn(navigator.clipboard, "readText");
  fireEvent(container.querySelector(".term-host")!, new MouseEvent("auxclick", { button: 1, bubbles: true }));
  expect(read).not.toHaveBeenCalled();
  expect(term.paste).not.toHaveBeenCalled();
});

// S-SE-3 (terminal.9)
test("Ctrl+right-click leaves the context menu and clipboard alone", () => {
  const { container } = renderWithApi(<TerminalView session={terminalSession()} />);
  const read = vi.spyOn(navigator.clipboard, "readText");
  const event = new MouseEvent("contextmenu", { button: 2, ctrlKey: true, bubbles: true, cancelable: true });
  fireEvent(container.querySelector(".term-host")!, event);
  expect(event.defaultPrevented).toBe(false);
  expect(read).not.toHaveBeenCalled();
  expect(term.paste).not.toHaveBeenCalled();
});

// S-SE-3
test("bell notifies only when enabled and highlights until the pane is focused", async () => {
  const notify = vi.fn(function () {});
  Object.assign(notify, { permission: "granted" });
  vi.stubGlobal("Notification", notify);
  const { api, container } = renderWithApi(<TerminalView session={terminalSession()} />);
  const bell = term.onBell.mock.calls[0]![0] as () => void;
  act(() => bell());
  expect(notify).not.toHaveBeenCalled();
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, bell_notify: true, attention_highlight: true } }));
  act(() => bell());
  expect(notify).toHaveBeenCalledWith("Terminal bell", { body: terminalSession().title });
  expect(container.querySelector(".term")).toHaveClass("term-attention");
  fireEvent.focusIn(container.querySelector(".term-host")!);
  expect(container.querySelector(".term")).not.toHaveClass("term-attention");
});

// S-SE-3
test("terminal completion highlights an unfocused pane without replaying old completions", () => {
  const { api, container } = renderWithApi(<TerminalView session={terminalSession()} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, attention_highlight: true } }));
  act(() => api.emit("transcript-appended", { session_id: "s1", item: { seq: 1, at: "t", event: { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null } } }));
  expect(container.querySelector(".term")).toHaveClass("term-attention");
  fireEvent.focusIn(container.querySelector(".term-host")!);
  expect(container.querySelector(".term")).not.toHaveClass("term-attention");
});

// S-GL-6 (UI_AUDIT_3 finding 2)
test("the terminal's input is named in the interface language, and the name says how to leave", () => {
  setLanguage("vi");
  renderWithApi(<TerminalView session={terminalSession()} />);
  expect(Terminal.strings.promptLabel).toBe("Terminal. Nhấn Ctrl+Tab để rời khỏi terminal.");
  expect(Terminal.strings.tooMuchOutput).toBe("Quá nhiều nội dung để đọc to. Di chuyển qua từng dòng để đọc.");
  expect(term.open).toHaveBeenCalled();
});

// S-GL-6 (UI_AUDIT_3 finding 2): Tab is the shell's (completion), so Ctrl+Tab and Ctrl+Shift+Tab leave the terminal
test("Ctrl+Tab and Ctrl+Shift+Tab move the focus to the next and the previous control outside the terminal", () => {
  renderWithApi(<><button type="button">before</button><TerminalView session={terminalSession()} /><button type="button">after</button></>);
  const keys = vi.mocked(term.attachCustomKeyEventHandler).mock.calls.at(-1)![0] as (e: KeyboardEvent) => boolean;
  const press = (init: KeyboardEventInit) => keys(new KeyboardEvent("keydown", { cancelable: true, ...init }));
  expect(press({ key: "Tab" })).toBe(true);
  expect(press({ key: "Tab", shiftKey: true })).toBe(true);
  expect(press({ key: "Tab", ctrlKey: true })).toBe(false);
  expect(screen.getByRole("button", { name: "after" })).toHaveFocus();
  expect(press({ key: "Tab", ctrlKey: true, shiftKey: true })).toBe(false);
  expect(screen.getByRole("button", { name: "before" })).toHaveFocus();
  expect(press({ key: "v", ctrlKey: true })).toBe(false); // still the browser's paste
  expect(press({ key: "c", ctrlKey: true })).toBe(true);
});
