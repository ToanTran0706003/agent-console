import { act, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";
import { QuitConfirm } from "./QuitConfirm";

const work = { sessions: 1, terminals: 2, uncounted: false };

// S-SE-10
test("asks_with_counts_and_defaults_to_stay", async () => {
  const { api, user } = renderWithApi(<App />);
  await screen.findByTestId("shell-empty");
  act(() => { useUi.getState().setView("settings"); setLanguage("en"); });
  const opener = screen.getAllByRole("button")[0]!;
  opener.focus();
  await act(async () => api.emit("app://quit-requested", work));
  const dialog = screen.getByRole("dialog", { name: "Quit Agent Console?" });
  const stay = within(dialog).getByRole("button", { name: "Stay" });
  expect(dialog).toHaveAccessibleDescription("1 agent session and 2 terminals are still running. Quitting stops them.");
  expect(within(dialog).getByText("Turn this off in Settings › General")).toBeVisible();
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
    ["vi", 2, 0, "2 phiên agent vẫn đang chạy. Thoát sẽ dừng chúng."],
    ["vi", 0, 2, "2 terminal vẫn đang chạy. Thoát sẽ dừng chúng."],
    ["en", 1, 0, "1 agent session is still running. Quitting stops it."],
    ["en", 0, 1, "1 terminal is still running. Quitting stops it."],
    ["en", 2, 0, "2 agent sessions are still running. Quitting stops them."],
    ["en", 0, 2000, "2,000 terminals are still running. Quitting stops them."],
    ["en", 0, 0, "Some work is still running. Quitting stops it."],
  ] as const;
  for (const [language, sessions, terminals, description] of cases) {
    await act(async () => {
      setLanguage(language);
      api.emit("app://quit-requested", { sessions, terminals, uncounted: false });
    });
    expect(screen.getByRole("dialog")).toHaveAccessibleDescription(description);
  }
});

// S-SE-10
test("uncounted_uses_generic_sentence", async () => {
  const { api } = renderWithApi(<QuitConfirm />);
  await act(async () => { setLanguage("vi"); api.emit("app://quit-requested", { ...work, uncounted: true }); });
  const dialog = screen.getByRole("dialog", { name: "Thoát Agent Console?" });
  expect(dialog).toHaveAccessibleDescription("Một số việc vẫn đang chạy. Thoát sẽ dừng chúng.");
  expect(within(dialog).getByText("Tắt hỏi trong Cài đặt › Chung")).toBeVisible();
  act(() => setLanguage("en"));
  expect(dialog).toHaveAccessibleDescription("Some work is still running. Quitting stops it.");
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
  expect(error).toHaveTextContent("Could not quit Agent Console.");
  expect(error).toHaveTextContent("Quit request failed");
  expect(stay).toHaveFocus();
});

// S-SE-10
test("pending_request_at_mount_is_shown", async () => {
  const api = new FakeApi();
  const pending = vi.spyOn(api, "appQuitPending").mockResolvedValue(work);
  renderWithApi(<QuitConfirm />, api);
  await act(async () => setLanguage("en"));
  expect(screen.getByRole("dialog", { name: "Quit Agent Console?" })).toBeInTheDocument();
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
  await act(async () => api.emit("app://quit-requested", { sessions: 3, terminals: 0, uncounted: false }));
  await act(async () => fail(new Error("boom")));
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveAccessibleDescription("3 agent sessions are still running. Quitting stops them.");
  expect(within(dialog).queryByText("Could not quit Agent Console.")).not.toBeInTheDocument();
});
