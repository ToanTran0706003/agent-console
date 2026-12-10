import css from "./terminal.css?raw";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { requestClearHistory } from "./tmux";
import { beforeEach, expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { useSettings } from "../../state/settings";
import { useSessions } from "../../state/sessions";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { TerminalView } from "./TerminalView";
import { terminalTheme } from "./theme";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useReboots } from "../hosts/RebootDialog";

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
  clear: vi.fn(), clearSelection: vi.fn(),
  paste: vi.fn(),
  options: {},
  registerLinkProvider: () => ({ dispose() {} }), parser: { registerOscHandler: vi.fn((_id: number, _handler: (data: string) => boolean) => ({ dispose: vi.fn() })), registerCsiHandler: vi.fn(() => ({ dispose: vi.fn() })) },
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
  useReboots.setState({ byHost: {}, readAt: {} });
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

// S-VI-9
test("no_band_above_the_terminal", () => {
  const { container } = renderWithApi(<TerminalView session={terminalSession({ state: "working" })} />);
  const root = container.querySelector(".term")!;
  expect([...root.children].map(child => child.className)).toEqual(["term-host", "term-line"]);
  expect(container.querySelector(".term-exit")).toBeNull();
});
// S-UB-8, S-VI-5: the host-maintenance banner keeps its existing position and styling.
test("reboot_banner_keeps_its_plate_outside_the_prompt_line", () => {
  const { container } = renderWithApi(<TerminalView session={terminalSession({ state: "working", host_id: "ssh:test" })} />);
  act(() => useReboots.setState({ byHost: { "ssh:test": { hostId: "ssh:test", phase: "following", mode: { AfterTurns: { max_wait_min: 30 } }, working: [], waitedS: 0, sinceSendS: 65, error: null, askedAgain: false } } }));
  const banner = screen.getByRole("status");
  expect(banner).toHaveClass("term-reboot");
  expect(banner).toHaveTextContent("1:05");
  expect(banner.parentElement).toHaveClass("term");
  expect(banner.nextElementSibling).toHaveClass("term-line");
  expect(container.querySelector(".term-exit")).toBeNull();
  expect(css).toMatch(/\.term-reboot\s*\{[^}]*padding:\s*8px 16px;[^}]*background:\s*var\(--card\)/);
});
// S-VI-5: the status bar supplies the lower rule; the terminal line supplies only the upper one.
test("prompt_line_has_one_rule_above_and_below", () => {
  expect(css).toMatch(/\.term-line\s*>\s*\.prompt-line\s*\{\s*border-top:\s*1px solid var\(--border\);\s*border-bottom:\s*0;/);
});
// S-VI-3, S-VI-7
test("terminal_footer_joins_the_terminal_surface", () => {
  expect(css).toMatch(/\.term-line\s*\{[^}]*background:\s*var\(--terminal-bg\)/);
  expect(css).toMatch(/\.term-line\s*>\s*\.prompt-line\s*\{[^}]*font:\s*400 11px\/16px var\(--font-data\)/);
  expect(css).toMatch(/\.term-line-note\s*\{[^}]*font:\s*400 11px\/16px var\(--font-data\)/);
});
// S-VI-7
test("terminal_follows_the_theme", () => {
  expect(css).toContain("background: var(--terminal-bg)");
  expect(css).toContain("color: var(--terminal-fg)");
  try {
    for (const [theme, background, foreground] of [["dark", "#111113", "#d9d9d9"], ["light", "#ffffff", "#1d1d1f"]]) {
      document.documentElement.dataset.theme = theme;
      expect(terminalTheme(SETTINGS_BLOCK_DEFAULTS.terminal)).toMatchObject({ background, foreground, cursorAccent: background });
      expect(terminalTheme({ ...SETTINGS_BLOCK_DEFAULTS.terminal, color_overrides: { background: "#123456", red: "#654321", cursorAccent: "#abcdef" } })).toMatchObject({ background: "#123456", red: "#654321", cursorAccent: "#abcdef" });
    }
  } finally { delete document.documentElement.dataset.theme; }
});
// S-VI-16: xterm lifts low-contrast ANSI pairs using its existing contrast floor.
test("light_ansi_palette_meets_the_floor", () => {
  document.documentElement.dataset.theme = "light";
  try {
    renderWithApi(<TerminalView session={terminalSession()} />);
    expect(term.options).toMatchObject({ minimumContrastRatio: 4.5, theme: {
      background: "#ffffff", foreground: "#1d1d1f",
      black: "#1d1d1f", brightBlack: "#818383", red: "#c23621", brightRed: "#d9452f",
      green: "#1f9a1e", brightGreen: "#23a822", yellow: "#8f8f1f", brightYellow: "#a3a31f",
      blue: "#492ee1", brightBlue: "#5833ff", magenta: "#b02fb0", brightMagenta: "#c43ac4",
      cyan: "#2a96a1", brightCyan: "#1f9fab", white: "#8a8d94", brightWhite: "#55575e",
    } });
  } finally { delete document.documentElement.dataset.theme; }
});
// S-UB-13
test("offline_screen_dims_and_hides_cursor", async () => {
  const session = terminalSession({ state: "disconnected", reconnect: { attempt: 2, next_in_s: 15 } });
  const { container, rerender, api } = renderWithApi(<TerminalView session={session} />);
  const write = vi.spyOn(api, "ptyWrite");
  expect(container.querySelector(".term")).toHaveAttribute("data-offline");
  expect(term.options).toMatchObject({ disableStdin: true });
  expect(term.write).toHaveBeenCalledWith("\x1b[?25l");
  expect(css).toMatch(/\.term\[data-offline\] \.term-host\s*\{\s*opacity:\s*0\.6/);
  const setData = vi.fn();
  fireEvent.copy(container.querySelector(".term-host")!, { clipboardData: { setData } });
  expect(setData).toHaveBeenCalledWith("text/plain", "sel");
  rerender(<TerminalView session={{ ...session, state: "working", reconnect: null }} />);
  await waitFor(() => expect(term.options).toMatchObject({ disableStdin: false }));
  expect(term.write).not.toHaveBeenCalledWith("\x1b[?25h");
  expect(write).not.toHaveBeenCalled();
});
// S-VI-16
test.each(["light", "dark"])("contrast_floor_is_4_5_in_both_themes %s", theme => {
  document.documentElement.dataset.theme = theme;
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  expect(term.options).toMatchObject({ minimumContrastRatio: 4.5 });
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, min_contrast: 7 } }));
  expect(term.options).toMatchObject({ minimumContrastRatio: 7 });
  delete document.documentElement.dataset.theme;
});
// S-VI-16
test("text_inset_and_rows_at_the_bottom", () => {
  const { container, api } = renderWithApi(<TerminalView session={terminalSession()} />);
  expect(css).toMatch(/\.term-host\s*\{[^}]*justify-content:\s*flex-end/);
  expect(css).toContain("margin: 12px 8px 4px 20px");
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, padding_x: 10, padding_y: 6 } }));
  expect(container.querySelector(".term-host")).toHaveStyle({ margin: "6px 10px 6px 10px" });
});
// S-VI-16
test("focus_mark_only_from_the_keyboard", () => {
  const { container } = renderWithApi(<TerminalView session={terminalSession()} />);
  const root = container.querySelector(".term")!;
  fireEvent.pointerDown(window);
  fireEvent.focusIn(root);
  expect(root).not.toHaveAttribute("data-kbd-focus");
  fireEvent.focusOut(root);
  fireEvent.keyDown(window, { key: "Tab" });
  fireEvent.focusIn(root);
  expect(root).toHaveAttribute("data-kbd-focus");
  fireEvent.focusOut(root);
  expect(root).not.toHaveAttribute("data-kbd-focus");
});
// S-GL-9
test("reduced_motion_never_blinks", () => {
  const motion = vi.spyOn(window, "matchMedia").mockReturnValue({ matches: true, addEventListener: vi.fn(), removeEventListener: vi.fn() } as unknown as MediaQueryList);
  const { api } = renderWithApi(<TerminalView session={terminalSession()} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, cursor_blink: true } }));
  expect(term.options).toMatchObject({ cursorBlink: false });
  motion.mockRestore();
});// S-VI-5, S-UB-13
test("state_message_replaces_find", async () => {
  const session = terminalSession({ state: "disconnected", reconnect: { attempt: 2, next_in_s: 15 } });
  const { container, rerender, api } = renderWithApi(<TerminalView session={session} />);
  const retry = vi.spyOn(api, "sessionReconnect");
  const stop = vi.spyOn(api, "sessionReconnectStop");
  expect(screen.getByRole("status")).toHaveClass("term-line-note");
  expect(screen.getByText("Disconnected · reconnecting in 15 s")).toBeInTheDocument();
  expect(container.querySelector('[data-visual="idle"]')).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Find in the terminal" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try now" }));
  fireEvent.click(screen.getByRole("button", { name: "Stop reconnecting" }));
  expect(retry).toHaveBeenCalledWith("s1");
  expect(stop).toHaveBeenCalledWith("s1");
  rerender(<TerminalView session={{ ...session, state: "working", reconnect: null }} />);
  const find = screen.getByRole("button", { name: "Find in the terminal" });
  fireEvent.click(find);
  const input = screen.getByRole("textbox", { name: "Find in the terminal" }) as HTMLInputElement;
  expect(input).toHaveFocus();
  input.value = "needle";
  fireEvent.click(find);
  expect(input).toHaveFocus();
  expect(input.selectionStart).toBe(0);
  expect(input.selectionEnd).toBe(6);
});
// S-TM-3
test.each([{ code: 1, state: "error" as const, visual: "fail", text: "Exited · code 1" }, { code: null, state: "exited" as const, visual: "idle", text: "Exited" }])("exit_is_said_in_the_line $code", async ({ code, state, visual, text }) => {
  const { container, api } = renderWithApi(<TerminalView session={terminalSession({ state })} />);
  act(() => useTranscript.getState().load("s1", [exitItem(1, code)]));
  const note = screen.getByRole("status");
  expect(note).toHaveClass("term-line-note");
  expect(note.classList.contains("bad")).toBe(state === "error");
  expect(screen.getByText(text)).toBeInTheDocument();
  expect(note.querySelector(`[data-visual="${visual}"]`)).toBeInTheDocument();
  expect(container.querySelector(".term-exit")).toBeNull();
  await act(async () => {});
  fireEvent.click(screen.getByRole("button", { name: "Restart" }));
  await waitFor(() => expect(api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(2));
  expect(term.reset).toHaveBeenCalled();
});
// S-VI-5: open failure wins over an already-frozen session; exit wins over both.
test.each(["open", "exit"])("one_notice_at_a_time_in_priority_order %s", async kind => {
  const api = new FakeApi();
  api.failNext("ptyOpen", "[failed] open failed");
  renderWithApi(<TerminalView session={terminalSession({ state: kind === "exit" ? "error" : "working", watchdog_frozen: true })} />, api);
  // S-TM-3: an Error session says its exit at once, so there the open's failure is awaited without its words
  if (kind === "open") await screen.findByText(/The terminal could not be opened/);
  else {
    await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
    await act(async () => {});
  }
  if (kind === "exit") act(() => useTranscript.getState().load("s1", [exitItem(1, 1)]));
  expect(screen.getAllByRole("status")).toHaveLength(1);
  expect(screen.getByRole("status")).toHaveClass("term-line-note");
  expect(screen.queryByText(/Frozen:/)).toBeNull();
  expect(screen.getByRole("button", { name: kind === "exit" ? "Restart" : "Try again" })).toBeInTheDocument();
});
// S-VI-5, S-RS-3, S-RS-4, S-UB-12, S-UB-13
test("m21_notices_keep_their_buttons", async () => {
  const session = terminalSession({ state: "working", host_id: "ssh:test", watchdog_frozen: true });
  const api = new FakeApi();
  const view = renderWithApi(<TerminalView session={session} />, api);
  await act(async () => {});
  expect(screen.getByRole("status")).toHaveClass("term-line-note");
  expect(screen.getByText(/Frozen:/)).toBeInTheDocument();
  // Input failure wins over frozen, and remains inline until a successful write.
  vi.spyOn(api, "ptyWrite").mockRejectedValueOnce(new Error("[io] failed"));
  const input = term.onData.mock.calls[0]![0] as (data: string) => void;
  await act(async () => { input("a"); });
  expect(screen.getByRole("status")).toHaveClass("term-line-note", "bad");
  expect(screen.queryByText(/Frozen:/)).toBeNull();
  expect(screen.getByRole("status").querySelector("button")).toBeNull();
  // Clear confirmation wins over input and frozen, with both original actions.
  act(() => { expect(requestClearHistory("s1")).toBe(true); });
  expect(screen.getByRole("status")).toHaveTextContent("Press Ctrl+K again to clear the scrollback");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(screen.getByRole("status")).toHaveClass("bad");
  act(() => { requestClearHistory("s1"); });
  fireEvent.click(screen.getByRole("button", { name: "Clear scrollback" }));
  expect(term.clear).toHaveBeenCalledOnce();
  expect(api.calls.some(c => c.name === "sessionClearHistory")).toBe(true);
  view.unmount();
  // Open failure preserves the Retry action and a retry removes that notice.
  const failed = new FakeApi();
  failed.failNext("ptyOpen", "failed");
  renderWithApi(<TerminalView session={terminalSession({ state: "working" })} />, failed);
  await screen.findByText(/The terminal could not be opened/);
  expect(screen.getByRole("status")).toHaveClass("term-line-note", "bad");
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
});
// S-VI-5, S-UB-13
test("reconnect_beats_open_and_frozen_but_clear_beats_reconnect", async () => {
  const api = new FakeApi();
  api.failNext("ptyOpen", "failed");
  const session = terminalSession({ state: "working", host_id: "ssh:test", watchdog_frozen: true });
  const { rerender } = renderWithApi(<TerminalView session={session} />, api);
  await screen.findByText(/The terminal could not be opened/);
  rerender(<TerminalView session={{ ...session, state: "disconnected", reconnect: { attempt: 2, next_in_s: 15 } }} />);
  expect(screen.getAllByRole("status")).toHaveLength(1);
  expect(screen.getByRole("status")).toHaveTextContent("reconnecting in 15 s");
  act(() => { requestClearHistory("s1"); });
  expect(screen.getAllByRole("status")).toHaveLength(1);
  expect(screen.getByRole("status")).toHaveTextContent("Press Ctrl+K again");
});

// S-VI-1: replaces the two prior ring expectations; Windows notification checks stay intact.
// S-SE-3
test("bell_never_draws_a_ring", async () => {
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
  expect(container.querySelector(".term")).not.toHaveClass("term-attention");
  fireEvent.focusIn(container.querySelector(".term-host")!);
  expect(container.querySelector(".term")).not.toHaveClass("term-attention");
});

// S-SE-3
test("terminal_completion_never_draws_a_ring", () => {
  const { api, container } = renderWithApi(<TerminalView session={terminalSession()} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { ...api.seed.settings.terminal, attention_highlight: true } }));
  act(() => api.emit("transcript-appended", { session_id: "s1", item: { seq: 1, at: "t", event: { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null } } }));
  expect(container.querySelector(".term")).not.toHaveClass("term-attention");
  fireEvent.focusIn(container.querySelector(".term-host")!);
  expect(container.querySelector(".term")).not.toHaveClass("term-attention");
});

// S-VI-5: T08 dependency is intentionally unwired until CEO MERGED.
test("terminal_has_prompt_line_below", () => {
  const session = terminalSession({ state: "working", host_id: "local", worktree: mkWorktree({ path: "/home/demo/work/app", branch: "fix/terminal" }) });
  const { container } = renderWithApi(<TerminalView session={session} />);
  act(() => useSessions.getState().upsert(session));
  const line = container.querySelector(".term")!.lastElementChild!;
  expect(line).toHaveClass("term-line");
  expect(line.querySelector(".prompt-host")).not.toBeNull();
  expect(line.querySelector(".prompt-host")).toHaveTextContent("This computer");
  expect(line.querySelector(".prompt-dir")).toHaveTextContent("work/app");
  expect(line.querySelector(".prompt-dir")).toHaveAttribute("title", "/home/demo/work/app");
  expect(line.querySelector(".prompt-branch")).toHaveTextContent("fix/terminal");
  expect(line).toHaveTextContent("Find");
  expect(line).toHaveTextContent("Ctrl+F");
  fireEvent.click(screen.getByRole("button", { name: "Find in the terminal" }));
  expect(screen.getByRole("textbox", { name: "Find in the terminal" })).toHaveFocus();
});
