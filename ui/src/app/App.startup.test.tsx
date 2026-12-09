import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, onTestFinished, test, vi } from "vitest";
import App from "./App";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import type { Session } from "../bindings/Session";
import { useAccounts } from "../state/accounts";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import { useFlash } from "../ui/flash";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
}

// S-GL-12
test("sessions_failure_keeps_shell_and_offers_retry", async () => {
  const api = new FakeApi();
  api.failNext("sessionsList", "[io] Could not read saved sessions");
  await act(async () => { renderWithApi(<App />, api); });

  const sidebar = screen.queryByRole("navigation");
  expect(sidebar, "a failed session list should leave the sidebar mounted").toBeInTheDocument();
  const failure = within(sidebar!).getByRole("alert");
  expect(failure).toHaveTextContent("Không tải được phiên");
  expect(within(failure).getByRole("button", { name: "Thử lại" })).toHaveFocus();
  expect(within(sidebar!).getByText("Máy")).toBeVisible();
});

// S-GL-12
test("hosts_failure_is_local", async () => {
  const api = new FakeApi();
  api.failNext("hostsList", "[io] Could not read saved hosts");
  await act(async () => { renderWithApi(<App />, api); });

  const sidebar = screen.queryByRole("navigation");
  expect(sidebar, "a failed host list should leave the sidebar mounted").toBeInTheDocument();
  expect(within(sidebar!).getByText("Máy")).toBeVisible();
  expect(within(sidebar!).getByRole("button", { name: "Tạo phiên mới cho Project A" })).toBeVisible();
  const failure = within(sidebar!).getByRole("alert");
  expect(failure).toHaveTextContent("Không tải được máy");
  expect(within(failure).getByRole("button", { name: "Thử lại" })).toHaveFocus();
});

// S-GL-12
test("app_info_failure_is_silent", async () => {
  const api = new FakeApi();
  const appInfo = vi.spyOn(api, "appInfo").mockRejectedValue("[io] Version information is unavailable");
  await act(async () => { renderWithApi(<App />, api); });

  expect(screen.queryByRole("main"), "a failed version check should leave the shell mounted").toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
  await act(async () => useUi.getState().openSettings("about"));
  expect(screen.getByRole("heading", { name: "Giới thiệu" })).toBeVisible();
  expect(screen.queryByText("Tên ứng dụng và phiên bản")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(appInfo).toHaveBeenCalledTimes(2);
});

// S-GL-12
test("about_retries_app_info_to_open_the_data_folder", async () => {
  const api = new FakeApi();
  api.failNext("appInfo", "[io] Version information is unavailable");
  const openFolder = vi.spyOn(api, "openFolder");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await act(async () => useUi.getState().openSettings("about"));

  await user.click(screen.getByRole("button", { name: "Mở thư mục dữ liệu" }));
  expect(openFolder).toHaveBeenCalledWith(api.seed.appInfo.data_dir);
});

// S-GL-12
test("app_info_success_shows_the_about_version_line", async () => {
  const api = new FakeApi();
  const pending = deferred<typeof api.seed.appInfo>();
  vi.spyOn(api, "appInfo").mockReturnValue(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  await act(async () => useUi.getState().openSettings("about"));
  expect(screen.queryByText("Tên ứng dụng và phiên bản")).toBeNull();
  await act(async () => { pending.resolve(api.seed.appInfo); });
  expect(screen.getByText(`Termplex ${api.seed.appInfo.version}`)).toBeVisible();
});

// S-GL-12
test("settings_failure_offers_restart_and_copy", async () => {
  const browserLanguage = vi.spyOn(navigator, "language", "get").mockReturnValue("vi-VN");
  onTestFinished(() => { browserLanguage.mockRestore(); });
  const api = new FakeApi();
  api.failNext("settingsGet", "[io] Database file is locked");
  const { user } = renderWithApi(<App />, api);

  const failure = await screen.findByRole("alert");
  expect(failure).toHaveTextContent("Không mở được dữ liệu của ứng dụng");
  const actions = within(failure);
  expect(actions.getAllByRole("heading")).toHaveLength(1);
  expect(actions.getByRole("heading", { name: "Không mở được dữ liệu của ứng dụng" }).querySelector("svg")).toBeInTheDocument();
  expect(actions.getByText("Không đọc hoặc ghi được tệp").tagName).toBe("P");
  const restart = actions.queryByRole("button", { name: "Khởi động lại ứng dụng" });
  expect(restart, "the fatal startup screen should offer to restart the app").toBeInTheDocument();
  expect(screen.queryByRole("navigation")).toBeNull();
  await user.click(actions.getByText("Chi tiết"));
  expect(actions.getByText("Database file is locked")).toBeVisible();
  const copy = vi.spyOn(navigator.clipboard, "writeText");
  const copyButton = actions.getByRole("button", { name: "Sao chép chi tiết" });
  expect(copyButton).toHaveClass("btn-outline");
  await user.click(copyButton);
  expect(copy).toHaveBeenCalledWith("Không đọc hoặc ghi được tệp\n\n[io] Database file is locked");
  await user.click(restart!);
  await user.click(actions.getByRole("button", { name: "Đóng" }));
  expect(api.calls.map(call => call.name)).toEqual(expect.arrayContaining(["appRestart", "windowClose"]));
});

// S-GL-12
// S-GL-13
test("settings_failure_uses_system_language_and_retranslates", async () => {
  const browserLanguage = vi.spyOn(navigator, "language", "get").mockReturnValue("en-US");
  onTestFinished(() => { browserLanguage.mockRestore(); });
  renderWithApi(<App />, previewFake("startup-settings-error"));

  const failure = await screen.findByRole("alert");
  expect.soft(failure, "startup error follows the browser language").toHaveTextContent("Couldn't read or write a file");
  act(() => setLanguage("vi"));
  expect(failure).toHaveTextContent("Không đọc hoặc ghi được tệp");
});

// S-GL-12
test("project_events_and_partial_updates_preserve_project_load_status", async () => {
  const api = new FakeApi();
  const pending = deferred<typeof api.seed.projects>();
  vi.spyOn(api, "projectsList").mockReturnValueOnce(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  const [project] = api.seed.projects;
  act(() => api.emit("projects-changed", [project!]));
  expect(useProjects.getState()).toMatchObject({ loaded: false, error: null, projects: [project] });
  await act(async () => { pending.reject("[io] Could not read saved projects"); });
  const { error } = useProjects.getState();
  act(() => useProjects.getState().setAll(api.seed.projects));
  expect(useProjects.getState()).toMatchObject({ loaded: false, error });
  expect(screen.getByRole("alert")).toBeVisible();
  await act(async () => { await useProjects.getState().load(api); });
  expect(useProjects.getState()).toMatchObject({ loaded: true, error: null });
});

// S-GL-12
test("session_reload_keeps_events_received_during_a_stale_snapshot", async () => {
  const api = new FakeApi();
  await act(async () => { renderWithApi(<App />, api); });
  const snapshot = await api.sessionsList();
  const [before, removed] = snapshot;
  const newer = { ...before!, title: "Changed during reload", updated_at: "2026-11-26T09:00:00Z" };
  before!.updated_at = "2026-11-26T08:00:00Z";
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  let reload!: Promise<void>;
  act(() => { reload = useSessions.getState().load(api); });
  act(() => {
    api.emit("session-changed", newer);
    api.emit("session-removed", { id: removed!.id });
  });
  await act(async () => { pending.resolve(snapshot); await reload; });
  expect(useSessions.getState().byId).not.toHaveProperty(removed!.id);
  expect(useSessions.getState().byId[newer.id]).toEqual(newer);
});

// S-GL-12
test("session_reload_keeps_a_snapshot_newer_than_the_pending_event", async () => {
  const api = new FakeApi();
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  const saved = { ...api.seed.sessions[0]!, updated_at: "2026-11-26T09:00:00.123456789+00:00" };
  const older = { ...saved, title: "Changed before the snapshot", updated_at: "2026-11-26T09:00:00.123456788Z" };
  act(() => api.emit("session-changed", older));
  await act(async () => { pending.resolve([saved]); });

  expect(useSessions.getState().byId[saved.id]).toEqual(saved);
});

// S-GL-12: on equal timestamps the snapshot wins: it already holds that event.
test("session_reload_keeps_the_snapshot_on_a_timestamp_tie", async () => {
  const api = new FakeApi();
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  const saved = { ...api.seed.sessions[0]!, title: "Second rename", updated_at: "2026-11-26T09:00:00Z" };
  act(() => api.emit("session-changed", { ...saved, title: "First rename" }));
  await act(async () => { pending.resolve([saved]); });

  expect(useSessions.getState().byId[saved.id]?.title).toBe("Second rename");
});

// S-GL-12: events are compared with the snapshot's record, so of two same-second events newer than it, the later one wins.
test("session_reload_keeps_the_later_of_two_events_with_the_same_timestamp", async () => {
  const api = new FakeApi();
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  const saved = { ...api.seed.sessions[0]!, title: "Before reload", updated_at: "2026-11-26T08:00:00Z" };
  act(() => {
    api.emit("session-changed", { ...saved, title: "First rename", updated_at: "2026-11-26T09:00:00Z" });
    api.emit("session-changed", { ...saved, title: "Second rename", updated_at: "2026-11-26T09:00:00Z" });
  });
  await act(async () => { pending.resolve([saved]); });

  expect(useSessions.getState().byId[saved.id]?.title).toBe("Second rename");
});

// S-GL-12: the core returns data_dir only after its health check; while app info stays unreadable the button explains why.
test("about_explains_a_disabled_data_folder_button", async () => {
  const api = new FakeApi();
  const appInfo = vi.spyOn(api, "appInfo").mockRejectedValue(new Error("[io] Version information is unavailable"));
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await act(async () => useUi.getState().openSettings("about"));
  await waitFor(() => expect(appInfo).toHaveBeenCalledTimes(2));

  const open = screen.getByRole("button", { name: "Mở thư mục dữ liệu" });
  expect(open).toBeDisabled();
  expect(open).toHaveAccessibleDescription("Chưa đọc được thư mục dữ liệu. Khởi động lại ứng dụng để thử lại.");
  expect(screen.getByText("Chưa đọc được thư mục dữ liệu. Khởi động lại ứng dụng để thử lại.")).toBeVisible();
});

// S-GL-12
test("split_view_hides_title_and_team_counts_until_sessions_are_ready", async () => {
  const api = new FakeApi();
  const lead: Session = { ...api.seed.sessions[0]!, title: "Phiên chính", state: "working", team: { role: "lead" } };
  const worker: Session = { ...api.seed.sessions[1]!, title: "Phiên thành viên", state: "working", team: { role: "worker", lead_id: lead.id } };
  api.seed.sessions.splice(0, api.seed.sessions.length, lead, worker);
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  act(() => {
    api.emit("session-changed", lead);
    api.emit("session-changed", worker);
    useUi.getState().setView("grid");
  });
  const grid = within(screen.getByRole("region", { name: "Xem song song" }));
  const leadPane = within(grid.getByRole("group", { name: lead.title }));
  const total = "2 phiên đang hoạt động cùng lúc";
  const team = "1 worker";
  expect.soft(grid.queryByLabelText(total), "numeric title while loading").toBeNull();
  expect.soft(leadPane.queryByText(team), "team count while loading").toBeNull();
  await act(async () => { pending.reject("[io] Could not read saved sessions"); });
  expect.soft(grid.queryByLabelText(total), "numeric title after failure").toBeNull();
  expect.soft(leadPane.queryByText(team), "team count after failure").toBeNull();

  await user.click(within(screen.getByRole("navigation")).getByRole("button", { name: "Thử lại" }));
  expect(grid.getByLabelText(total)).toBeVisible();
  expect(leadPane.getByText(team)).toBeVisible();
});

// S-GL-12
test("pending_or_failed_sessions_hide_totals_and_empty_lists", async () => {
  const api = new FakeApi();
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  const sidebar = within(screen.getByRole("navigation"));
  const project = sidebar.getByRole("button", { name: /^Project A ·/ });
  act(() => useUi.getState().toggleProject(api.seed.projects[0]!.id));
  expect(project).toHaveAttribute("aria-expanded", "true");
  expect(project).not.toHaveAccessibleName(/\d+ phiên/);
  expect(sidebar.getByRole("button", { name: /^Máy này ·/ })).not.toHaveAccessibleName(/\d+ phiên/);
  expect(sidebar.queryByText("Chưa có phiên")).toBeNull();
  expect(sidebar.getByRole("button", { name: "Tạo phiên mới cho Project A" })).toBeVisible();
  await act(async () => { pending.reject("[io] Could not read saved sessions"); });
  expect(sidebar.queryByText("Chưa có phiên")).toBeNull();
  const session = { ...api.seed.sessions[0]!, state: "needs_permission", unread: true } as const;
  act(() => api.emit("session-changed", session));
  expect(screen.queryByTestId("splitview-badge")).toBeNull();
  expect(screen.queryByRole("button", { name: /^Cần bạn ·/ })).toBeNull();
  expect(within(screen.getByRole("contentinfo")).queryByText(/đang làm ·/)).toBeNull();
  act(() => useUi.getState().setView("grid"));
  const main = within(screen.getByRole("main"));
  expect(main.queryByText("Không có phiên nào ở nhóm này.")).toBeNull();
  expect(main.queryByRole("button", { name: /\d+$/ })).toBeNull();
  act(() => api.emit("session-removed", { id: session.id }));
  expect(main.queryByText("Không có phiên nào ở nhóm này.")).toBeNull();
  await act(async () => useSessions.getState().load(api));
  expect(screen.getByTestId("splitview-badge")).toBeVisible();
});

// S-GL-12
test("a_late_sidebar_error_does_not_steal_focus", async () => {
  const api = new FakeApi();
  const pending = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(pending.promise);
  await act(async () => { renderWithApi(<App />, api); });
  const filter = screen.getByRole("searchbox");
  filter.focus();
  await act(async () => { pending.reject("[io] Could not read saved sessions"); });
  expect(screen.getByRole("alert")).toBeVisible();
  expect(filter).toHaveFocus();
});

// S-GL-12
test("a_failed_retry_keeps_focus_where_the_user_left_it", async () => {
  const api = new FakeApi();
  api.failNext("sessionsList", "[io] Could not read saved sessions");
  const { user } = renderWithApi(<App />, api);
  const retry = await within(await screen.findByRole("alert")).findByRole("button", { name: "Thử lại" });
  const first = deferred<Session[]>();
  const second = deferred<Session[]>();
  vi.spyOn(api, "sessionsList").mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
  expect(retry).toHaveFocus();
  await user.keyboard("{Enter}");
  await act(async () => { first.reject("[io] First retry failed"); });
  expect(retry).toHaveFocus();
  await user.keyboard("{Enter}");
  const filter = screen.getByRole("searchbox");
  await user.click(filter);
  await act(async () => { second.reject("[io] Second retry failed"); });
  expect(retry).toBeEnabled();
  expect(filter).toHaveFocus();
});

// S-GL-12
test("shell_only_invites_the_first_project_after_an_empty_success", async () => {
  const api = new FakeApi();
  api.seed.projects.length = 0;
  const pending = deferred<typeof api.seed.projects>();
  vi.spyOn(api, "projectsList").mockReturnValueOnce(pending.promise);
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  const shell = within(screen.getByTestId("shell-empty"));
  const hint = "Nhấn Ctrl+N để tạo phiên mới";
  expect(shell.queryByRole("heading", { name: "Thêm dự án đầu tiên" })).toBeNull();
  expect.soft(shell.queryByText(hint), "creation hint while loading projects").toBeVisible();
  await act(async () => { pending.reject("[io] Could not read saved projects"); });
  const retry = within(await screen.findByRole("alert")).getByRole("button", { name: "Thử lại" });
  expect(shell.queryByRole("heading", { name: "Thêm dự án đầu tiên" })).toBeNull();
  expect.soft(shell.queryByText(hint), "creation hint after project load fails").toBeVisible();
  await user.click(retry);
  expect(await shell.findByRole("heading", { name: "Thêm dự án đầu tiên" })).toBeVisible();
});

// S-GL-12
test("shell_offers_a_new_session_with_a_creation_only_hint_after_session_failure", async () => {
  const api = new FakeApi();
  api.failNext("sessionsList", "[io] Could not read saved sessions");
  await act(async () => { renderWithApi(<App />, api); });
  const shell = within(screen.getByTestId("shell-empty"));
  expect(shell.getByRole("button", { name: "Phiên mới" })).toBeVisible();
  expect(shell.queryByText("Nhấn Ctrl+N để tạo phiên mới")).toBeVisible();
});

// S-GL-12
test("sidebar_copy_is_inside_details_and_retry_stays_visible", async () => {
  const api = new FakeApi();
  api.failNext("projectsList", "[io] Could not read saved projects");
  const { user } = renderWithApi(<App />, api);
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("button", { name: "Thử lại" })).toBeVisible();
  const summary = alert.getByText("Chi tiết", { selector: "summary" });
  expect(within(summary.parentElement!).queryByText("Sao chép chi tiết")).toBeInTheDocument();
  await user.click(summary);
  expect(alert.getByRole("button", { name: "Sao chép chi tiết" })).toBeVisible();
});

// S-GL-12
test("collapsed_sidebar_error_opens_from_a_named_warning_button", async () => {
  const api = new FakeApi();
  api.seed.settings.sidebar.collapsed = true;
  api.failNext("sessionsList", "[io] Could not read saved sessions");
  const { user } = renderWithApi(<App />, api);
  const sidebar = within(await screen.findByRole("navigation"));
  const warning = sidebar.queryByRole("button", { name: "Không tải được phiên" });
  expect(warning).toBeVisible();
  expect(sidebar.queryByRole("button", { name: "Thử lại" })).toBeNull();
  warning!.focus();
  await user.keyboard("{Enter}");
  const dialog = within(screen.getByRole("dialog", { name: "Không tải được phiên" }));
  expect(dialog.getByRole("button", { name: "Thử lại" })).toHaveFocus();
  await user.tab();
  expect(dialog.getByText("Chi tiết", { selector: "summary" })).toHaveFocus();
  await user.tab();
  expect(dialog.getByRole("button", { name: "Đóng" })).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(warning).toHaveFocus();
  await user.click(warning!);
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Thử lại" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(sidebar.getByRole("button", { name: "Mở rộng" })).toHaveFocus();
});

// S-GL-12
test("retry_reloads_only_that_store", async () => {
  const api = new FakeApi();
  api.failNext("projectsList", "[io] Could not read saved projects");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("alert");

  const retry = screen.queryByRole("button", { name: "Thử lại" });
  expect(retry, "a failed project list should offer a local retry").toBeInTheDocument();
  expect(retry).toHaveFocus();
  await user.click(retry!);

  expect(await screen.findByRole("button", { name: "Tạo phiên mới cho Project A" })).toBeVisible();
  expect(screen.queryByRole("alert")).toBeNull();
  const loads = ["settingsGet", "appInfo", "projectsList", "sessionsList", "hostsList"];
  expect(api.calls.filter(call => loads.includes(call.name)).map(call => call.name).sort()).toEqual(
    ["appInfo", "hostsList", "projectsList", "projectsList", "sessionsList", "settingsGet"],
  );
});

// S-RS-27
test("an_unclean_exit_is_said_once_at_start", async () => {
  const api = new FakeApi();
  api.seed.appInfo.unclean_exit = { version: "0.2.9", started_at: "2026-12-09T08:00:00Z" };
  const appInfo = vi.spyOn(api, "appInfo");
  const text = "Lần trước Termplex không đóng bình thường. Chi tiết nằm trong thư mục nhật ký (Cài đặt > Giới thiệu).";
  const said = () => useFlash.getState().messages.filter(message => message.text === text);
  await act(async () => { renderWithApi(<App />, api); });

  await waitFor(() => expect(said()).toHaveLength(1));
  expect(screen.getByText(text)).toBeVisible();
  // a later read of the same answer (the CLI check again) says nothing more
  await act(async () => { await useAccounts.getState().refreshHealth(); });
  expect(appInfo).toHaveBeenCalledTimes(2);
  expect(said()).toHaveLength(1);
});
