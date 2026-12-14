// S-RS-4: a terminal view whose output stopped reaching it opens again; a view that went lets its output go; a view
// that cannot attach says so in place, with a way to try again.
import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { PtyAttach } from "../../bindings/PtyAttach";
import type { Session } from "../../bindings/Session";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useAccounts } from "../../state/accounts";
import { Flash } from "../../ui/flash";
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

beforeEach(() => {
  vi.clearAllMocks();
  term.write.mockImplementation(() => {});
  term.cols = 80;
  term.rows = 24;
  term.options = {};
  fit.fit.mockImplementation(() => Object.assign(term, { cols: 120, rows: 30 }));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  setLanguage("en");
});

const terminalSession = (partial: Partial<Session> = {}) => mkSession({ id: "s1", mode: "terminal", ...partial });

/** The fake, with what each of its `ptyOpen` calls answered. */
function fakeWithAnswers() {
  const api = new FakeApi();
  const answers: PtyAttach[] = [];
  const open = api.ptyOpen.bind(api);
  vi.spyOn(api, "ptyOpen").mockImplementation(async (...args) => {
    const answer = await open(...args);
    answers.push(answer);
    return answer;
  });
  return { api, answers };
}

// S-RS-4
test("unmount_detaches_its_subscription", async () => {
  const { api, answers } = fakeWithAnswers();
  const { unmount } = renderWithApi(<TerminalView session={terminalSession()} />, api);
  await waitFor(() => expect(answers).toHaveLength(1));
  const { subscription } = answers[0]!;
  expect(subscription).not.toBeNull();
  // the open's answer reaches the view
  await act(async () => {});
  unmount();
  expect(api.calls.filter(c => c.name === "ptyDetach").map(c => c.args)).toEqual([["s1", subscription]]);
});

// S-RS-4
test("pty_lost_reopens_and_resets_before_backlog", async () => {
  const { api, answers } = fakeWithAnswers();
  // xterm runs a write's callback once what was written before it is drawn
  term.write.mockImplementation((_data: string, done?: () => void) => done?.());
  renderWithApi(<TerminalView session={terminalSession()} />, api);
  await waitFor(() => expect(answers).toHaveLength(1));
  await act(async () => {});
  term.write.mockClear();
  term.reset.mockClear();
  act(() => api.losePty("s1"));
  await waitFor(() => expect(answers).toHaveLength(2));
  expect(answers[1]!.subscription).not.toBe(answers[0]!.subscription);
  // the screen is cleared, then the backlog is written again
  const backlog = term.write.mock.calls.findIndex(([data]) => String(data).includes("fake shell"));
  expect(backlog).toBeGreaterThanOrEqual(0);
  expect(term.reset).toHaveBeenCalledTimes(1);
  expect(term.reset.mock.invocationCallOrder[0]).toBeLessThan(term.write.mock.invocationCallOrder[backlog]!);
});

// S-RS-4
test("window_resync_reopens_mounted_terminals", async () => {
  const { api, answers } = fakeWithAnswers();
  renderWithApi(<><TerminalView session={terminalSession()} /><TerminalView session={terminalSession({ id: "s2" })} /></>, api);
  await waitFor(() => expect(answers).toHaveLength(2));
  await act(async () => {});
  act(() => api.emit("window-resync", null));
  await waitFor(() => expect(answers).toHaveLength(4));
  expect(api.calls.filter(c => c.name === "ptyOpen").map(c => c.args[0]).sort()).toEqual(["s1", "s1", "s2", "s2"]);
});

// S-RS-4
test("failed_open_shows_inline_retry", async () => {
  const { api, answers } = fakeWithAnswers();
  api.failNext("ptyOpen", "The system cannot find the file specified.");
  const { user } = renderWithApi(<TerminalView session={terminalSession()} />, api);
  const said = "The terminal could not be opened: Something went wrong";
  await waitFor(() => expect(screen.queryByText(said)).not.toBeNull());
  expect(screen.getByText(said).closest('[role="status"]')).not.toBeNull();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(answers).toHaveLength(1));
  expect(screen.queryByText(said)).toBeNull();
  // the button went with the bar: the keys go to the terminal again
  expect(term.focus).toHaveBeenCalled();
});

// S-RS-4
test("not_running_shows_inline_state", async () => {
  const { api, answers } = fakeWithAnswers();
  // an owned remote session whose terminal is not running: there is nothing to attach to (a sleeping one says Asleep, S-TM-3)
  const remote = terminalSession({ id: "s-remote", host_id: "wsl:Ubuntu", state: "waiting_input" });
  api.sessions.push(remote);
  const { user } = renderWithApi(<TerminalView session={remote} />, api);
  await waitFor(() => expect(screen.queryByText("The terminal is not running.")).not.toBeNull());
  expect(answers).toEqual([{ subscription: null }]);
  await user.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(answers).toHaveLength(2));
  await waitFor(() => expect(screen.queryByText("The terminal is not running.")).not.toBeNull());
  // nothing was attached, so there is nothing to detach
  expect(api.calls.filter(c => c.name === "ptyDetach")).toEqual([]);
});

// S-RS-4
test("window_resync_leaves_a_stopped_terminal_alone", async () => {
  const { api, answers } = fakeWithAnswers();
  // an open starts a terminal that is not running: a resync must not wake a sleeping session (nor restart an exited one)
  renderWithApi(<TerminalView session={terminalSession({ state: "sleeping" })} />, api);
  await waitFor(() => expect(answers).toHaveLength(1));
  await act(async () => {});
  act(() => api.emit("window-resync", null));
  // long enough for an open the resync started to reach the api
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 0)); });
  expect(api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(1);
});

// S-RS-4
test("not_running_gives_way_to_the_reconnect_card", async () => {
  const { api, answers } = fakeWithAnswers();
  // a remote session that lost its connection: the reconnect card says so, with its own Retry now
  const remote = terminalSession({ id: "s-remote", host_id: "wsl:Ubuntu", state: "disconnected", reconnect: { attempt: 1, next_in_s: 5 } });
  api.sessions.push(remote);
  renderWithApi(<TerminalView session={remote} />, api);
  await waitFor(() => expect(answers).toEqual([{ subscription: null }]));
  await act(async () => {});
  expect(screen.getByText("Disconnected · reconnecting in 5 s")).not.toBeNull();
  expect(screen.queryByText("The terminal is not running.")).toBeNull();
});

// S-TM-3
test("a_sleeping_terminal_says_asleep_and_wakes_on_click", async () => {
  const { api, answers } = fakeWithAnswers();
  const sleeping = terminalSession({ state: "sleeping" });
  const { user, rerender } = renderWithApi(<TerminalView session={sleeping} />, api);
  // the view shows the last screen the core kept, and says why nothing runs there
  await waitFor(() => expect(answers).toHaveLength(1));
  const line = await screen.findByText("Asleep");
  expect(line.closest('[role="status"]')).not.toBeNull();
  expect(screen.queryByText("The terminal is not running.")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Wake" }));
  expect(api.calls.filter(c => c.name === "sessionWake").map(c => c.args)).toEqual([["s1"]]);
  // the wake reaches the view as a new state, which opens it again on the new process
  rerender(<TerminalView session={{ ...sleeping, state: "starting" }} />);
  await waitFor(() => expect(answers).toHaveLength(2));
  expect(screen.queryByText("Asleep")).toBeNull();
});

// S-TM-3
test("an_exited_terminal_without_an_exit_row_offers_restart", async () => {
  const { api, answers } = fakeWithAnswers();
  // after the app restarted, an ended terminal session is Exited with no exit item in its transcript
  const { user } = renderWithApi(<TerminalView session={terminalSession({ state: "exited" })} />, api);
  await waitFor(() => expect(answers).toHaveLength(1));
  const line = await screen.findByText("Exited");
  expect(line.closest('[role="status"]')).not.toBeNull();
  await user.click(screen.getByRole("button", { name: "Restart" }));
  // Restart is the open that may start the terminal
  await waitFor(() => expect(answers).toHaveLength(2));
  expect(vi.mocked(api.ptyOpen).mock.calls.map(call => call[4])).toEqual([false, true]);
  expect(screen.queryByText("Exited")).toBeNull();
});

// S-AC-17: a terminal start refused because its account is signed out offers that account's Sign in again in the error,
// which starts the account row's own sign-in: the Claude one, though a Codex account has the same e-mail.
test("a_signed_out_terminal_wake_offers_sign_in_again", async () => {
  const { api } = fakeWithAnswers();
  api.seed.accounts = [
    { id: "cl", provider: "claude", label: "ada@example.com", config_dir: "C:\fake\accounts\claude-cl", is_default: true },
    { id: "cx", provider: "codex", label: "ada@example.com", config_dir: "C:\fake\accounts\codex-cx", is_default: true },
  ];
  api.failNext("sessionWake", "[account_signed_out] ada@example.com: Sign in to this account again.");
  const { user } = renderWithApi(<><TerminalView session={terminalSession({ state: "sleeping", agent: "claude" })} /><Flash /></>, api);
  await useAccounts.getState().load();
  await user.click(await screen.findByRole("button", { name: "Wake" }));
  await user.click(await screen.findByRole("button", { name: "Sign in again" }));
  expect(api.calls.filter(c => c.name === "accountLogin").map(c => c.args.slice(0, 2))).toEqual([["claude", "cl"]]);
});
