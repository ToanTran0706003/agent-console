import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";
import { QuitConfirm } from "./QuitConfirm";

const work = { sessions: 1, terminals: 2, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: false };
test("quit describes kept remote terminals separately from stopping terminals", async () => {
  const api = previewFake("machines");
  const local = api.sessions.find(session => session.mode === "terminal" && session.host_id === "local")!;
  for (const session of api.sessions) session.state = "waiting_input";
  api.seed.settings.terminal.keep_terminals_running = false;
  api.seed.settings.general.confirm_close_running = true;
  for (const host_id of ["wsl:Ubuntu", "ssh:build-box"]) {
    const remote = { ...local, id: `terminal-${host_id}`, host_id, state: "disconnected" as const };
    api.sessions.push(remote);
    await api.sessionReconnect(remote.id);
  }
  await api.ptyOpen(local.id, 80, 24, () => {});
  renderWithApi(<QuitConfirm />, api);
  await act(async () => {
    setLanguage("en");
    await api.appQuit(false);
  });
  expect(await screen.findByRole("dialog")).toHaveAccessibleDescription("1 terminal is still running. Quitting stops it. 2 terminals on remote machines will keep running after quit. Reopen the app to reconnect.");
  act(() => setLanguage("vi"));
  expect(screen.getByRole("dialog")).toHaveAccessibleDescription("1 terminal vẫn đang chạy. Thoát sẽ dừng terminal đang chạy. 2 terminal trên máy khác vẫn chạy sau khi thoát. Mở lại ứng dụng để kết nối lại.");
  await act(async () => api.appQuit(true));
  expect(await api.ptyList()).toHaveLength(2);
});
test("m34_quit_kept_count_and_unknown", async () => {
  const { api, user } = renderWithApi(<QuitConfirm />);
  await act(async () => {
    setLanguage("en");
    api.emit("app://quit-requested", { sessions: 1, terminals: 0, kept_local_terminals: 2, kept_remote_terminals: 0, uncounted: false });
  });
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveAccessibleDescription(/1 agent session is still running\. Quitting stops it\. 2 local terminals will keep running\./);
  await user.keyboard("{Enter}");
  expect(api.calls.filter(call => call.name === "appQuitCancel")).toHaveLength(1);
  expect(api.calls.filter(call => call.name === "hostStopAllLocal")).toHaveLength(0);
  await act(async () => api.emit("app://quit-requested", { sessions: 0, terminals: 0, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: true }));
  expect(screen.getByRole("dialog")).toHaveAccessibleDescription(/could not count/i);
  await user.click(screen.getByRole("button", { name: "Quit" }));
  expect(api.calls.filter(call => call.name === "appQuit")).toHaveLength(1);
});

test("m34_tray_count_updates_on_exit_locale_and_unknown", async () => {
  const api = new FakeApi();
  const info = { id: "hosted", pid: 1, title: null, started_at: "", hosted: true, unjobbed: false, history_error: false };
  const list = vi.spyOn(api, "ptyList").mockResolvedValue([info, { ...info, id: "other" }]);
  const tooltip = vi.spyOn(api, "hostSetTrayCountText");
  renderWithApi(<QuitConfirm />, api);
  await act(async () => { setLanguage("en"); api.emit("window-visible", false); });
  await waitFor(() => expect(tooltip).toHaveBeenLastCalledWith("Termplex · 2 hosted terminals"));
  list.mockResolvedValue([info]);
  await act(async () => api.emit("term-ended", { tab_id: "other", code: 0 }));
  await waitFor(() => expect(tooltip).toHaveBeenLastCalledWith("Termplex · 1 hosted terminal"));
  act(() => setLanguage("vi"));
  await waitFor(() => expect(tooltip).toHaveBeenLastCalledWith("Termplex · 1 terminal được host quản lý"));
  list.mockRejectedValue(new Error("unavailable"));
  await act(async () => api.emit("term-ended", { tab_id: "other", code: 0 }));
  await waitFor(() => expect(tooltip).toHaveBeenLastCalledWith("Termplex · Không đếm được terminal"));
  await act(async () => api.emit("window-visible", true));
  const calls = tooltip.mock.calls.length;
  await act(async () => api.emit("term-ended", { tab_id: "other", code: 0 }));
  expect(tooltip).toHaveBeenCalledTimes(calls);
});

// S-SE-10
test("asks_with_counts_and_defaults_to_stay", async () => {
  const { api, user } = renderWithApi(<App />);
  await screen.findByTestId("shell-empty");
  act(() => { useUi.getState().setView("settings"); setLanguage("en"); });
  const opener = screen.getAllByRole("button")[0]!;
  opener.focus();
  await act(async () => api.emit("app://quit-requested", work));
  const dialog = screen.getByRole("dialog", { name: "Quit Termplex?" });
  const stay = within(dialog).getByRole("button", { name: "Stay" });
  expect(dialog).toHaveAccessibleDescription("1 agent session and 2 terminals are still running. Quitting stops them.");
  expect(within(dialog).getByText("Turn this off in Settings > General")).toBeVisible();
  expect(stay).toHaveFocus();
  await user.tab();
  expect(within(dialog).getByRole("button", { name: "Quit" })).toHaveFocus();
  await user.tab();
  expect(within(dialog).getByRole("button", { name: "Close" })).toHaveFocus();
  await user.tab();
  expect(stay).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(dialog).not.toBeInTheDocument();
  expect(opener).toHaveFocus();
  expect(api.calls.filter(call => call.name === "appQuitCancel")).toHaveLength(1);
});

// S-SE-10
test("zero_counts_are_dropped", async () => {
  const { api } = renderWithApi(<QuitConfirm />);
  const cases = [
    ["vi", 1, 0, "1 phiên vẫn đang chạy. Thoát sẽ dừng phiên đang chạy."],
    ["vi", 2, 0, "2 phiên vẫn đang chạy. Thoát sẽ dừng phiên đang chạy."],
    ["vi", 0, 2, "2 terminal vẫn đang chạy. Thoát sẽ dừng terminal đang chạy."],
    ["en", 1, 0, "1 agent session is still running. Quitting stops it."],
    ["en", 0, 1, "1 terminal is still running. Quitting stops it."],
    ["en", 2, 0, "2 agent sessions are still running. Quitting stops them."],
    ["en", 0, 2000, "2,000 terminals are still running. Quitting stops them."],
    ["en", 0, 0, "Some work is still running. Quitting stops it."],
  ] as const;
  for (const [language, sessions, terminals, description] of cases) {
    await act(async () => {
      setLanguage(language);
      api.emit("app://quit-requested", { sessions, terminals, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: false });
    });
    expect(screen.getByRole("dialog")).toHaveAccessibleDescription(description);
  }
});

// S-SE-10
test("uncounted_uses_generic_sentence", async () => {
  const { api } = renderWithApi(<QuitConfirm />);
  await act(async () => { setLanguage("vi"); api.emit("app://quit-requested", { ...work, uncounted: true }); });
  const dialog = screen.getByRole("dialog", { name: "Thoát Termplex?" });
  expect(dialog).toHaveAccessibleDescription("Không đếm được hết việc đang chạy. Một số terminal có thể chạy tiếp sau khi thoát.");
  expect(within(dialog).getByText("Tắt hỏi trong Cài đặt > Chung")).toBeVisible();
  act(() => setLanguage("en"));
  expect(dialog).toHaveAccessibleDescription("Could not count all running work. Some terminals may keep running after quit.");
});

// S-SE-10
test("quit_calls_app_quit_force", async () => {
  const api = new FakeApi();
  let finish!: () => void;
  const quit = vi.spyOn(api, "appQuit").mockImplementation(() => new Promise<void>(resolve => { finish = resolve; }));
  const { user } = renderWithApi(<QuitConfirm />, api);
  await act(async () => { setLanguage("en"); api.emit("app://quit-requested", work); });
  const button = screen.getByRole("button", { name: "Quit" });
  expect(button).toHaveClass("btn-destructive");
  await user.dblClick(button);
  expect(quit).toHaveBeenCalledExactlyOnceWith(true);
  expect(button).toBeDisabled();
  expect(screen.getByRole("button", { name: "Stay" })).toBeDisabled();
  await user.keyboard("{Escape}");
  expect(api.calls.filter(call => call.name === "appQuitCancel")).toHaveLength(0);
  await act(async () => finish());
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

// S-SE-10
test("stay_cancels_and_closes", async () => {
  const { api, user } = renderWithApi(<QuitConfirm />);
  await act(async () => { setLanguage("vi"); api.emit("app://quit-requested", work); });
  await user.click(screen.getByRole("button", { name: "Ở lại" }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  await act(async () => api.emit("app://quit-requested", work));
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(api.calls.filter(call => call.name === "appQuitCancel")).toHaveLength(2);
  expect(api.calls.filter(call => call.name === "appQuit")).toHaveLength(0);
});

// S-SE-10
test("failed_quit_keeps_dialog_and_focus", async () => {
  const api = new FakeApi();
  let reject!: (error: Error) => void;
  vi.spyOn(api, "appQuit").mockImplementationOnce(() => new Promise<void>((_, fail) => { reject = fail; }));
  const { user } = renderWithApi(<QuitConfirm />, api);
  await act(async () => { setLanguage("en"); api.emit("app://quit-requested", work); });
  const dialog = screen.getByRole("dialog");
  const stay = within(dialog).getByRole("button", { name: "Stay" });
  await user.click(within(dialog).getByRole("button", { name: "Quit" }));
  (document.activeElement as HTMLElement).blur();
  await act(async () => reject(new Error("Quit request failed")));
  expect(dialog).toBeInTheDocument();
  const error = within(dialog).getByRole("alert");
  expect(error).toHaveTextContent("Could not quit Termplex.");
  expect(error).toHaveTextContent("Quit request failed");
  expect(stay).toHaveFocus();
});

// S-SE-10
test("pending_request_at_mount_is_shown", async () => {
  const api = new FakeApi();
  const pending = vi.spyOn(api, "appQuitPending").mockResolvedValue(work);
  renderWithApi(<QuitConfirm />, api);
  await act(async () => setLanguage("en"));
  expect(screen.getByRole("dialog", { name: "Quit Termplex?" })).toBeInTheDocument();
  expect(pending).toHaveBeenCalledTimes(1);
});

// S-SE-10
test("enter_on_quit_still_stays", async () => {
  const api = new FakeApi();
  const quit = vi.spyOn(api, "appQuit");
  const { user } = renderWithApi(<QuitConfirm />, api);
  await act(async () => { setLanguage("en"); api.emit("app://quit-requested", work); });
  await user.tab();
  expect(screen.getByRole("button", { name: "Quit" })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(quit).not.toHaveBeenCalled();
  expect(api.calls.filter(call => call.name === "appQuitCancel")).toHaveLength(1);
});

// S-SE-10
test("stale_failure_is_not_shown_on_a_newer_request", async () => {
  const api = new FakeApi();
  let fail!: (error: Error) => void;
  vi.spyOn(api, "appQuit").mockImplementation(() => new Promise<void>((_, reject) => { fail = reject; }));
  const { user } = renderWithApi(<QuitConfirm />, api);
  await act(async () => { setLanguage("en"); api.emit("app://quit-requested", work); });
  await user.click(screen.getByRole("button", { name: "Quit" }));
  await act(async () => api.emit("app://quit-requested", { sessions: 3, terminals: 0, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: false }));
  await act(async () => fail(new Error("boom")));
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveAccessibleDescription("3 agent sessions are still running. Quitting stops them.");
  expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
});
