import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { LostEntry } from "../../bindings/LostEntry";
import type { RestoreResult } from "../../bindings/RestoreResult";
import { FakeApi } from "../../ipc/fake";
import { teamSeed } from "../../ipc/seed";
import { renderWithApi } from "../../test/render";
import { useHosts } from "../../state/hosts";
import { useMonitor } from "../../state/monitor";
import { useSessions } from "../../state/sessions";
import { useProjects } from "../../state/projects";
import { useUi } from "../../state/ui";
import { formatDateTime, setLanguage } from "../../i18n";
import { HostsSection } from "../sidebar/HostsSection";
import { Palette } from "../palette/Palette";
import { LostSessions } from "./LostSessions";
import { HostPanel } from "./HostPanel";
import { SessionMenu } from "../sidebar/SessionMenu";

afterEach(() => { vi.restoreAllMocks(); setLanguage("vi"); });
const entry = (sessionId: string, hostId = "wsl:test"): LostEntry => ({ sessionId, hostId, teamLeadId: null, reason: "wsl_stopped", foundAt: "2026-11-23T01:02:00Z", conversation: true });
async function setup(count = 1, view: "list" | "sidebar" | "palette" | "panel" = "list") {
  const api = new FakeApi();
  const base = (await api.sessionsList())[0]!;
  const sessions = Array.from({ length: count }, (_, i) => ({ ...base, id: `lost-${i}`, title: `Task ${i}`, host_id: "wsl:test", agent: "claude" as const, team: null }));
  const rows = sessions.map(s => entry(s.id));
  const list = vi.spyOn(api, "lostList").mockImplementation(async () => structuredClone(rows));
  vi.spyOn(api, "lostDismiss").mockImplementation(async ids => { for (const id of ids) { const i = rows.findIndex(r => r.sessionId === id); if (i >= 0) rows.splice(i, 1); } api.emit("lost-changed", null); });
  const restore = vi.spyOn(api, "lostRestore");
  const rendered = renderWithApi(view === "list" ? <LostSessions /> : view === "sidebar" ? <HostsSection /> : view === "panel" ? <HostPanel hostId="wsl:test" name="Ubuntu" onClose={() => {}} /> : <Palette />, api);
  await act(async () => {
    useMonitor.setState({ snapshots: { "wsl:test": { ...api.seed.monitorSnapshots[0]!, host_id: "wsl:test", state: "stopped" } } });
    useHosts.setState({ hosts: [{ id: "wsl:test", name: "Ubuntu", distro: "Test", kind: "wsl", enabled: true, target: null, work_root: null }] });
    useSessions.setState({ byId: Object.fromEntries(sessions.map(s => [s.id, s])), loaded: true });
    useProjects.setState({ projects: [{ ...api.seed.projects[0]!, id: base.project_id, name: "Project Test" }] });
  });
  return { list, restore, rows, ...rendered };
}

// S-GL-14
test("refreshes_on_lost_changed_only", async () => {
  const { api, list } = await setup();
  const calls = list.mock.calls.length;
  const team = await new FakeApi(teamSeed()).teamView("team-lead");
  await act(async () => {
    api.emit("session-changed", useSessions.getState().byId["lost-0"]!);
    api.emit("session-removed", { id: "unrelated" });
    api.emit("team-changed", team);
  });
  const unrelated = list.mock.calls.length - calls;
  const beforeLost = list.mock.calls.length;
  await act(async () => { api.emit("lost-changed", null); });
  expect({ unrelated, lost: list.mock.calls.length - beforeLost }).toEqual({ unrelated: 0, lost: 1 });
});

// S-UB-2
test("lost_list_groups_counts_pages_and_dismisses", async () => {
  const { api } = await setup(51);
  const region = await screen.findByRole("region", { name: "Ubuntu · 51" });
  expect(within(region).getAllByRole("article")).toHaveLength(50);
  const first = within(region).getAllByRole("article")[0]!;
  expect(first).toHaveTextContent("Task 0");
  expect(first).toHaveTextContent("Project Test");
  expect(first).toHaveTextContent("Claude");
  expect(first).toHaveTextContent("WSL đã dừng");
  expect(first).toHaveTextContent(formatDateTime(entry("").foundAt));
  expect(first).toHaveTextContent("Đã tìm thấy hội thoại");
  fireEvent.click(screen.getByRole("button", { name: "Trang sau" }));
  expect(within(region).getAllByRole("article")).toHaveLength(1);
  expect(within(region).getByRole("article")).toHaveTextContent("Task 50");
  fireEvent.click(within(region).getByRole("button", { name: "Bỏ qua" }));
  await act(async () => {});
  expect(api.lostDismiss).toHaveBeenCalledExactlyOnceWith(["lost-50"]);
  expect(screen.queryByText("Task 50")).toBeNull();
});

// S-UB-3
test("restore_is_explicit_pending_once_and_fresh_only_after_no_conversation", async () => {
  const { restore } = await setup();
  let finish!: (rows: RestoreResult[]) => void;
  restore.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  expect(screen.queryByRole("button", { name: "Mở agent mới trong worktree này" })).toBeNull();
  const button = await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục" });
  expect(restore).not.toHaveBeenCalled();
  fireEvent.click(button); fireEvent.click(button);
  fireEvent.click(screen.getByRole("button", { name: "Khởi động WSL Test và khôi phục tất cả" }));
  expect(restore).toHaveBeenCalledExactlyOnceWith(["lost-0"], false);
  await act(async () => { finish([{ sessionId: "lost-0", outcome: { kind: "NoConversation" } }]); });
  expect(screen.getByRole("status")).toHaveTextContent("Không tìm thấy hội thoại cũ");
  restore.mockResolvedValueOnce([{ sessionId: "lost-0", outcome: { kind: "Restored" } }]);
  fireEvent.click(screen.getByRole("button", { name: "Mở agent mới trong worktree này" }));
  await act(async () => {});
  expect(restore).toHaveBeenLastCalledWith(["lost-0"], true);
  expect(screen.getByRole("status")).toHaveTextContent("Đã khôi phục");
  expect(screen.queryByRole("button", { name: "Mở agent mới trong worktree này" })).toBeNull();
  expect(button).toBeDisabled();
});

// S-UB-3
test("restore_all_reports_each_result_and_keeps_failures", async () => {
  const { restore } = await setup(4);
  restore.mockResolvedValueOnce([
    { sessionId: "lost-0", outcome: { kind: "Restored" } },
    { sessionId: "lost-1", outcome: { kind: "AlreadyRunning" } },
    { sessionId: "lost-2", outcome: { kind: "Failed", reason: "host_offline" } },
    { sessionId: "lost-3", outcome: { kind: "Waiting" } },
  ]);
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục tất cả" }));
  await act(async () => {});
  expect(restore).toHaveBeenCalledExactlyOnceWith(["lost-0", "lost-1", "lost-2", "lost-3"], false);
  expect(screen.getAllByRole("status").map(s => s.textContent)).toEqual(["Đã khôi phục", "đã còn chạy", "Không khôi phục: Máy đang ngoại tuyến", "Đang chờ"]);
  expect(screen.getAllByRole("article")).toHaveLength(4);
  expect(screen.queryByRole("button", { name: "Mở agent mới trong worktree này" })).toBeNull();
});

// S-UB-2
test("sidebar_refreshes_lost_count_on_state_changes_not_snapshot_samples", async () => {
  const { list, rows } = await setup(2, "sidebar");
  expect(await screen.findByRole("button", { name: /Phiên đã mất · 2/ })).toBeInTheDocument();
  const calls = list.mock.calls.length;
  await act(async () => {
    useMonitor.setState({ snapshots: { "wsl:test": { ...new FakeApi().seed.monitorSnapshots[0]!, host_id: "wsl:test", state: "running" } } });
  });
  const changed = list.mock.calls.length;
  expect(changed).toBeGreaterThan(calls);
  await act(async () => { useMonitor.setState(s => ({ snapshots: { ...s.snapshots, "wsl:test": { ...s.snapshots["wsl:test"]!, uptime_s: 999 } } })); });
  expect(list).toHaveBeenCalledTimes(changed);
  rows.length = 0;
  await act(async () => { useMonitor.setState(s => ({ snapshots: { ...s.snapshots, "wsl:test": { ...s.snapshots["wsl:test"]!, state: "stopped" } } })); });
  expect(screen.queryByRole("button", { name: /Phiên đã mất/ })).toBeNull();
});

// S-UB-2
test("palette_has_one_lost_list_entry_and_opens_the_list", async () => {
  await setup(1, "palette");
  act(() => useUi.getState().setPaletteOpen(true));
  expect(screen.getByRole("combobox")).toHaveValue("");
  const options = screen.getAllByRole("option", { name: /^Phiên đã mất ·/ });
  expect(options).toHaveLength(1);
  fireEvent.click(options[0]!);
  expect(await screen.findByRole("article")).toHaveTextContent("Task 0");
  expect(useUi.getState().paletteOpen).toBe(false);
});

// S-UB-2
test("palette_lost_sessions_has_one_title_and_a_close_button", async () => {
  const { user } = await setup(1, "palette");
  setLanguage("en");
  act(() => useUi.getState().setPaletteOpen(true));
  await user.click(await screen.findByRole("option", { name: /^Lost sessions ·/ }));

  const dialog = await screen.findByRole("dialog", { name: "Lost sessions" });
  expect.soft(within(dialog).getAllByRole("heading", { name: "Lost sessions" })).toHaveLength(1);
  const close = within(dialog).queryByRole("button", { name: "Close" });
  expect(close).toBeVisible();
  await user.click(close!);
  expect(dialog).not.toBeInTheDocument();
});

// S-UB-5
test("team_report_lists_all_members_counts_and_confirms_discard_twice", async () => {
  const api = new FakeApi(teamSeed());
  vi.spyOn(api, "lostList").mockResolvedValue([ { ...entry("team-lead", "local"), teamLeadId: "team-lead", reason: "app_stopped" }, { ...entry("team-w1", "local"), teamLeadId: "team-lead", reason: "app_stopped" } ]);
  const report = vi.spyOn(api, "teamRestore").mockResolvedValue({ leadId: "team-lead", members: [["team-lead", { kind: "Restored" }], ["team-w1", { kind: "NotRestored", reason: "delivery_uncertain" }], ["team-w2", { kind: "Queued" }], ["team-w4", { kind: "LeftStopped" }]], queueRestored: 1, queueTotal: 2, messagesDelivered: 3, messagesTotal: 5 });
  const discard = vi.spyOn(api, "teamPendingDiscard").mockResolvedValue();
  const count = vi.spyOn(api, "teamPendingCount").mockResolvedValue({ tasks: 6, messages: 9 });
  renderWithApi(<LostSessions />, api);
  await act(async () => { await useSessions.getState().load(api); await useHosts.getState().load(api); });
  const lead = (await api.sessionsList()).find(s => s.id === "team-lead")!;
  const row = await screen.findByRole("article", { name: `Nhóm ${lead.title}` });
  expect(screen.getAllByRole("article")).toHaveLength(1);
  expect(within(row).queryByRole("button", { name: "Bỏ qua" })).toBeNull();
  expect(row).not.toHaveTextContent("worker đang xếp hàng");
  expect(row).not.toHaveTextContent("tin nhắn");
  fireEvent.click(within(row).getByRole("button", { name: "Khôi phục nhóm" }));
  await act(async () => {});
  expect(report).toHaveBeenCalledExactlyOnceWith("team-lead");
  const result = within(row).getByRole("region", { name: "Kết quả khôi phục nhóm" });
  expect(within(result).getAllByRole("listitem")).toHaveLength(4);
  const titles = useSessions.getState().byId;
  expect(within(result).getAllByRole("listitem").map(item => item.textContent)).toEqual([
    `${titles["team-lead"]!.title} · Đã khôi phục`,
    `${titles["team-w1"]!.title} · không chắc đã giao — không tự gửi lại`,
    `${titles["team-w2"]!.title} · Đã xếp hàng`,
    `${titles["team-w4"]!.title} · Giữ dừng theo lựa chọn`,
  ]);
  expect(result).toHaveTextContent("1/2 việc trong hàng chờ");
  expect(result).toHaveTextContent("3/5 tin nhắn");
  expect(result).toHaveTextContent("không chắc đã giao");
  expect(result).toHaveTextContent("2 tin nhắn chưa giao");
  const dismiss = within(result).getByRole("button", { name: "Bỏ qua" });
  expect(count).not.toHaveBeenCalled();
  fireEvent.click(dismiss);
  await act(async () => {});
  expect(discard).not.toHaveBeenCalled();
  // The counts are the backend's, read when the confirm opens: exactly what the discard deletes.
  expect(count).toHaveBeenCalledExactlyOnceWith("team-lead");
  const confirm = within(result).getByRole("button", { name: `Bỏ qua Nhóm ${lead.title}: 6 việc và 9 tin nhắn?` });
  fireEvent.click(confirm); fireEvent.click(confirm);
  await act(async () => {});
  expect(discard).toHaveBeenCalledExactlyOnceWith("team-lead", { tasks: 6, messages: 9 });
});

// S-UB-5
test("successful_team_report_survives_removal_from_the_lost_ledger", async () => {
  const seed = teamSeed();
  seed.lostEntries = [ { ...entry("team-lead", "local"), teamLeadId: "team-lead", reason: "app_stopped" }, { ...entry("team-w1", "local"), teamLeadId: "team-lead", reason: "app_stopped" } ];
  const api = new FakeApi(seed);
  renderWithApi(<LostSessions />, api);
  await act(async () => { await useSessions.getState().load(api); await useHosts.getState().load(api); });
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục nhóm" }));
  await act(async () => {});
  expect(await api.lostList()).toEqual([]);
  expect(screen.getByRole("region", { name: "Kết quả khôi phục nhóm" })).toHaveTextContent("1/1 việc trong hàng chờ");
});

// S-UB-3
test("waiting_for_terminal_capacity_can_be_retried_explicitly", async () => {
  const { restore } = await setup();
  restore.mockResolvedValueOnce([{ sessionId: "lost-0", outcome: { kind: "Waiting" } }]);
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục" }));
  await act(async () => {});
  expect(screen.getByRole("status")).toHaveTextContent("Đang chờ");
  expect(screen.getByRole("button", { name: "Khởi động WSL Test và khôi phục" })).toBeEnabled();
});

// S-UB-2
test("groups_hosts_and_translates_reason_and_conversation_values", async () => {
  const { api, rows } = await setup(3);
  rows[0]!.reason = "host_rebooted";
  rows[0]!.conversation = false;
  rows[1]!.hostId = "ssh:other";
  rows[1]!.reason = "wsl_restarted";
  rows[1]!.conversation = null;
  await act(async () => { api.emit("lost-changed", null); });
  expect(screen.getByRole("region", { name: "Ubuntu · 2" })).toHaveTextContent("Máy đã khởi động lại");
  const other = screen.getByRole("region", { name: "ssh:other · 1" });
  expect(other).toHaveTextContent("WSL đã khởi động lại");
  expect(other).not.toHaveTextContent(/hội thoại/i);
  expect(screen.getByText("Không tìm thấy hội thoại cũ")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Mở agent mới trong worktree này" })).toBeNull();
  act(() => setLanguage("en"));
  expect(screen.getByText("Host restarted")).toBeInTheDocument();
  expect(other).not.toHaveTextContent(/conversation/i);
  expect(screen.getByText("Previous conversation not found")).toBeInTheDocument();
});

// S-UB-3
test("another_loss_of_the_same_session_does_not_keep_the_previous_result", async () => {
  const { api, restore, rows } = await setup();
  restore.mockResolvedValueOnce([{ sessionId: "lost-0", outcome: { kind: "Restored" } }]);
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục" }));
  await act(async () => {});
  expect(screen.getByRole("status")).toHaveTextContent("Đã khôi phục");
  rows[0]!.foundAt = "2026-11-24T01:02:00Z";
  await act(async () => { api.emit("lost-changed", null); });
  expect(screen.queryByRole("status")).toBeNull();
  expect(screen.getByRole("button", { name: "Khởi động WSL Test và khôi phục" })).toBeEnabled();
});

// S-UB-2
test("dismiss_applies_to_one_loss_only", async () => {
  const { api, rows } = await setup();
  fireEvent.click(await screen.findByRole("button", { name: "Bỏ qua" }));
  await act(async () => {});
  expect(screen.queryByRole("article")).toBeNull();
  rows.push({ ...entry("lost-0"), foundAt: "2026-11-24T01:02:00Z" });
  await act(async () => { api.emit("lost-changed", null); });
  expect(screen.getByRole("article")).toHaveTextContent("Task 0");
});

// S-UB-2
test("host_panel_shows_lost_sessions_even_when_the_host_is_stopped", async () => {
  const errors = vi.spyOn(console, "error").mockImplementation(() => {});
  const { list } = await setup(1, "panel");
  await act(async () => { useMonitor.setState({ snapshots: { "wsl:test": { ...new FakeApi().seed.monitorSnapshots[0]!, host_id: "wsl:test", state: "stopped" } } }); });
  const dialog = screen.getByRole("dialog", { name: "Ubuntu" });
  expect(within(dialog).getByRole("article")).toHaveTextContent("Task 0");
  expect(within(dialog).getByText("Máy này đã dừng, ứng dụng không tự khởi động nó.")).toBeInTheDocument();
  expect(list).toHaveBeenCalled();
  expect(errors.mock.calls).toEqual([]);
});

// S-UB-3
test("a_rejected_batch_reports_the_failure_for_every_session", async () => {
  const { restore } = await setup(2);
  restore.mockRejectedValueOnce(new Error("network unavailable"));
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục tất cả" }));
  await act(async () => {});
  const statuses = screen.getAllByRole("status");
  expect(statuses).toHaveLength(2);
  for (const status of statuses) expect(within(status).getByText("Không khôi phục: Không thể khôi phục phiên")).toBeVisible();
  expect(screen.getAllByRole("article")).toHaveLength(2);
  expect(screen.getByRole("button", { name: "Khởi động WSL Test và khôi phục tất cả" })).toBeEnabled();
});

// S-GL-13
test("a coded restore failure keeps the safe recovery reason and the IPC code", async () => {
  const { restore, user } = await setup();
  restore.mockRejectedValueOnce(new Error("[host_busy] host_maintenance"));
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục" }));
  const status = within(await screen.findByRole("status"));
  expect(status.getByText("Máy đang bận")).toBeVisible();
  await user.click(status.getByText("Chi tiết", { selector: "summary" }));
  expect(status.getByText("host_maintenance")).toBeVisible();
  await user.click(status.getByRole("button", { name: "Sao chép chi tiết" }));
  expect(await navigator.clipboard.readText()).toContain("[host_busy] host_maintenance");
});

// S-UB-2
test("dismiss_failure_keeps_the_entry_and_shows_the_error", async () => {
  const { api } = await setup();
  vi.mocked(api.lostDismiss).mockRejectedValueOnce(new Error("ledger unavailable"));
  fireEvent.click(await screen.findByRole("button", { name: "Bỏ qua" }));
  await act(async () => {});
  expect(screen.getByRole("article")).toHaveTextContent("Task 0");
  expect(screen.getByRole("alert")).toHaveTextContent("Không thể bỏ qua phiên");
  expect(screen.getByRole("alert")).not.toHaveTextContent("ledger unavailable");
  act(() => setLanguage("en"));
  expect(screen.getByRole("alert")).toHaveTextContent("Could not dismiss the session");
  expect(screen.getByRole("alert")).not.toHaveTextContent("ledger unavailable");
});

// S-UB-2
test.each(["vi", "en"] as const)("null_conversation_has_no_line_%s", async language => {
  const { api, rows } = await setup();
  rows[0]!.conversation = null;
  await act(async () => { api.emit("lost-changed", null); });
  act(() => setLanguage(language));
  expect(screen.getByRole("article")).not.toHaveTextContent(/hội thoại|conversation/i);
});

// S-UB-2
test.each(["vi", "en"] as const)("list_load_failure_is_translated_%s", async language => {
  const api = new FakeApi();
  vi.spyOn(api, "lostList").mockRejectedValue(new Error("[process] sk-test-SECRET-123"));
  setLanguage(language);
  const { user } = renderWithApi(<LostSessions />, api);
  const alert = await screen.findByRole("alert");
  expect(alert).not.toHaveTextContent("sk-test-SECRET-123");
  expect(alert).toHaveTextContent(language === "vi" ? "Không thể tải danh sách phiên đã mất" : "Could not load lost sessions");
  await user.click(within(alert).getByRole("button", { name: language === "vi" ? "Sao chép chi tiết" : "Copy details" }));
  expect(await navigator.clipboard.readText()).not.toContain("sk-test-SECRET-123");
});

// S-UB-5
test("discard_pending_changed_shows_message_and_rereads_count", async () => {
  const api = new FakeApi(teamSeed());
  vi.spyOn(api, "lostList").mockResolvedValue([{ ...entry("team-lead", "local"), teamLeadId: "team-lead" }]);
  vi.spyOn(api, "teamRestore").mockResolvedValue({ leadId: "team-lead", members: [], queueTotal: 1, queueRestored: 1, messagesTotal: 3, messagesDelivered: 1 });
  const count = vi.spyOn(api, "teamPendingCount").mockResolvedValueOnce({ tasks: 4, messages: 2 }).mockResolvedValue({ tasks: 1, messages: 0 });
  const discard = vi.spyOn(api, "teamPendingDiscard").mockRejectedValueOnce(new Error("[invalid] pending_changed")).mockResolvedValue();
  renderWithApi(<LostSessions />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục nhóm" }));
  fireEvent.click(await screen.findByRole("button", { name: "Bỏ qua" }));
  fireEvent.click(await screen.findByRole("button", { name: /: 4 việc và 2 tin nhắn\?$/ }));
  await act(async () => {});
  expect(discard).toHaveBeenCalledExactlyOnceWith("team-lead", { tasks: 4, messages: 2 });
  expect(screen.getByRole("alert")).toHaveTextContent("Hàng chờ của nhóm đã thay đổi");
  expect(screen.getByRole("alert")).not.toHaveTextContent("pending_changed");
  // Read again; the new counts need their own press.
  expect(count).toHaveBeenCalledTimes(2);
  const again = screen.getByRole("button", { name: /: 1 việc và 0 tin nhắn\?$/ });
  act(() => setLanguage("en"));
  expect(screen.getByRole("alert")).toHaveTextContent("The team's queue changed");
  fireEvent.click(again);
  await act(async () => {});
  expect(discard).toHaveBeenLastCalledWith("team-lead", { tasks: 1, messages: 0 });
});

// S-UB-2
test("session_card_menu_keeps_restore_for_dismissed_lost_session", async () => {
  const api = new FakeApi();
  api.seed.lostEntries.push({ ...entry("s-exit", "wsl:Ubuntu"), conversation: null });
  api.seed.monitorSnapshots.find(s => s.host_id === "wsl:Ubuntu")!.state = "stopped";
  const lost = (await api.lostList()).find(e => e.teamLeadId === null)!;
  await api.lostDismiss([lost.sessionId]);
  expect((await api.lostList()).some(e => e.sessionId === lost.sessionId)).toBe(false);
  const session = (await api.sessionsList()).find(s => s.id === lost.sessionId)!;
  const restore = vi.spyOn(api, "lostRestore");
  renderWithApi(<SessionMenu session={session} x={10} y={10} onClose={() => {}} />, api);
  fireEvent.click(await screen.findByRole("menuitem", { name: "Khôi phục" }));
  await act(async () => {});
  expect(restore).toHaveBeenCalledExactlyOnceWith([lost.sessionId], false);
});

// S-UB-5
test.each(["restore", "discard"] as const)("team_%s_failure_never_displays_raw_error", async action => {
  const api = new FakeApi(teamSeed());
  vi.spyOn(api, "lostList").mockResolvedValue([{ ...entry("team-lead", "local"), teamLeadId: "team-lead" }]);
  const restore = vi.spyOn(api, "teamRestore").mockResolvedValue({ leadId: "team-lead", members: [], queueTotal: 0, queueRestored: 0, messagesTotal: 0, messagesDelivered: 0 });
  vi.spyOn(api, "teamPendingDiscard").mockRejectedValue(new Error("ledger unavailable"));
  if (action === "restore") restore.mockRejectedValue(new Error("ledger unavailable"));
  renderWithApi(<LostSessions />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục nhóm" }));
  if (action === "discard") {
    fireEvent.click(await screen.findByRole("button", { name: "Bỏ qua" }));
    fireEvent.click(await screen.findByRole("button", { name: /Bỏ qua Nhóm/ }));
  }
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("Không thể khôi phục phiên");
  expect(alert).not.toHaveTextContent("ledger unavailable");
  act(() => setLanguage("en"));
  expect(alert).toHaveTextContent("Could not restore the session");
  expect(alert).not.toHaveTextContent("ledger unavailable");
});

// S-UB-3
test.each(["stopped", "running"] as const)("restore_wording_uses_current_wsl_state_%s", async state => {
  const { api, rows } = await setup();
  rows[0]!.reason = state === "stopped" ? "host_rebooted" : "wsl_stopped";
  await act(async () => {
    useMonitor.setState(s => ({ snapshots: { ...s.snapshots, "wsl:test": { ...s.snapshots["wsl:test"]!, state } } }));
    api.emit("lost-changed", null);
  });
  expect(screen.getByRole("button", { name: state === "stopped" ? "Khởi động WSL Test và khôi phục" : "Khôi phục" })).toBeEnabled();
  expect(screen.getByRole("button", { name: state === "stopped" ? "Khởi động WSL Test và khôi phục tất cả" : "Khôi phục tất cả" })).toBeEnabled();
});

// S-UB-2
test("running_host_boot_change_refreshes_lost_badge_but_samples_do_not", async () => {
  const { list, rows } = await setup(1, "sidebar");
  const health = { ...new FakeApi().seed.monitorSnapshots.find(s => s.health)!.health!, bootId: "boot-one" };
  await act(async () => { useMonitor.setState(s => ({ snapshots: { ...s.snapshots, "wsl:test": { ...s.snapshots["wsl:test"]!, state: "running", health } } })); });
  const count = list.mock.calls.length;
  rows.push(entry("new-loss"));
  await act(async () => { useMonitor.setState(s => ({ snapshots: { ...s.snapshots, "wsl:test": { ...s.snapshots["wsl:test"]!, health: { ...health, bootId: "boot-two" } } } })); });
  expect(list).toHaveBeenCalledTimes(count + 1);
  expect(screen.getByRole("button", { name: /Phiên đã mất · 2/ })).toBeInTheDocument();
  await act(async () => { useMonitor.setState(s => ({ snapshots: { ...s.snapshots, "wsl:test": { ...s.snapshots["wsl:test"]!, uptime_s: 20, health: { ...health, bootId: "boot-two", readAtMs: 999 } } } })); });
  expect(list).toHaveBeenCalledTimes(count + 1);
});

// S-UB-3
test("pending_restore_survives_close_reopen_at_the_other_entry_point", async () => {
  const { restore, rerender } = await setup(1, "panel");
  let finish!: (rows: RestoreResult[]) => void;
  restore.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  fireEvent.click(within(await screen.findByRole("article", { name: "Task 0" })).getByRole("button", { name: /khôi phục/i }));
  rerender(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "Phiên đã mất" } });
  fireEvent.click(screen.getByRole("option", { name: /^Phiên đã mất ·/ }));
  fireEvent.click(within(await screen.findByRole("article", { name: "Task 0" })).getByRole("button", { name: /khôi phục/i }));
  expect(restore).toHaveBeenCalledExactlyOnceWith(["lost-0"], false);
  await act(async () => { finish([{ sessionId: "lost-0", outcome: { kind: "Restored" } }]); });
  expect(screen.getByRole("status")).toHaveTextContent("Đã khôi phục");
});

// S-UB-5
test("pending_team_and_report_survive_reopen_and_paging", async () => {
  const api = new FakeApi(teamSeed());
  const teamEntry = { ...entry("team-lead", "local"), teamLeadId: "team-lead" };
  vi.spyOn(api, "lostList").mockResolvedValue([teamEntry, ...Array.from({ length: 50 }, (_, i) => entry(`single-${i}`, "local"))]);
  let finish!: (report: Awaited<ReturnType<typeof api.teamRestore>>) => void;
  const restore = vi.spyOn(api, "teamRestore").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const { rerender } = renderWithApi(<LostSessions />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục nhóm" }));
  rerender(<div />); rerender(<LostSessions hostId="local" />);
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục nhóm" }));
  expect(restore).toHaveBeenCalledExactlyOnceWith("team-lead");
  await act(async () => { finish({ leadId: "team-lead", members: [["team-lead", { kind: "NotRestored", reason: "host_offline" }]], queueRestored: 1, queueTotal: 3, messagesDelivered: 2, messagesTotal: 7 }); });
  fireEvent.click(screen.getByRole("button", { name: "Trang sau" }));
  fireEvent.click(screen.getByRole("button", { name: "Trang trước" }));
  expect(screen.getByRole("region", { name: "Kết quả khôi phục nhóm" })).toHaveTextContent("5 tin nhắn chưa giao");
  expect(screen.getByRole("listitem")).toHaveTextContent("Không khôi phục: Máy đang ngoại tuyến");
});

test("m33_started_not_recorded_opens_terminal_without_retry_after_refresh", async () => {
  const { api, restore } = await setup();
  restore.mockResolvedValueOnce([{
    sessionId: "lost-0",
    outcome: { kind: "StartedNotRecorded", reason: "ledger_write_failed" },
  } as unknown as RestoreResult]);
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục" }));
  await act(async () => {});

  expect(screen.getByRole("status")).toHaveTextContent("Đã chạy nhưng chưa ghi nhận");
  expect(screen.getByRole("status")).toHaveTextContent("Agent đã chạy nhưng chưa lưu được kết quả khôi phục. Mở terminal để kiểm tra.");
  await act(async () => { api.emit("lost-changed", null); });
  expect(screen.queryByRole("button", { name: "Khởi động WSL Test và khôi phục" })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Khởi động WSL Test và khôi phục tất cả" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Mở terminal" }));
  expect(useUi.getState().currentSessionId).toBe("lost-0");
  expect(restore).toHaveBeenCalledTimes(1);

  act(() => setLanguage("en"));
  expect(screen.getByRole("status")).toHaveTextContent("Started, but not recorded");
  expect(screen.getByRole("status")).toHaveTextContent("The agent started. Its restore record could not be saved. Open the terminal to check it.");
  expect(screen.getByRole("button", { name: "Open terminal" })).toBeEnabled();
});

// S-UB-3
test.each([
  ["session_not_found", "Không tìm thấy phiên", "Session not found"],
  ["host_maintenance", "Máy đang bảo trì", "Host is under maintenance"],
  ["host_offline", "Máy đang ngoại tuyến", "Host is offline"],
  ["already_running", "Phiên đang chạy", "Session is already running"],
  ["session_not_lost", "Phiên không còn bị mất", "Session is no longer lost"],
  ["restore_unavailable", "Chưa thể khôi phục", "Restore is unavailable"],
  ["ledger_write_failed", "Không thể lưu kết quả khôi phục", "Could not save the restore result"],
  ["ledger_read_failed", "Không thể đọc danh sách phiên đã mất", "Could not read lost sessions"],
  ["restore_timed_out", "Khôi phục quá thời gian chờ", "Restore timed out"],
  ["restore_failed", "Không thể khôi phục phiên", "Could not restore the session"],
  ["preflight_failed", "Kiểm tra trước khôi phục thất bại", "Restore preflight failed"],
  ["delivery_uncertain", "không chắc đã giao — không tự gửi lại", "Delivery uncertain — never resent automatically"],
  ["unknown_code", "Không thể khôi phục phiên", "Could not restore the session"],
])("restore_errors_are_translated_%s", async (reason, viText, enText) => {
  const { restore } = await setup();
  restore.mockResolvedValueOnce([{ sessionId: "lost-0", outcome: { kind: "Failed", reason } }]);
  fireEvent.click(await screen.findByRole("button", { name: "Khởi động WSL Test và khôi phục" }));
  await act(async () => {});
  expect(screen.getByRole("status")).toHaveTextContent(`Không khôi phục: ${viText}`);
  act(() => setLanguage("en"));
  expect(screen.getByRole("status")).toHaveTextContent(`Not restored: ${enText}`);
});

// S-UB-5
test("team_member_errors_are_translated_in_both_languages", async () => {
  const api = new FakeApi(teamSeed());
  const codes = [
    ["remote_team_not_supported", "Chưa hỗ trợ khôi phục nhóm từ xa", "Remote team restore is not supported"],
    ["team_paused", "Nhóm đang tạm dừng", "Team is paused"],
    ["lead_restore_failed", "Không thể khôi phục trưởng nhóm", "Could not restore the team lead"],
    ["lead_not_restored", "Trưởng nhóm chưa được khôi phục", "Team lead has not been restored"],
    ["session_deleted", "Phiên đã bị xoá", "Session was deleted"],
    ["worker_restore_failed", "Không thể khôi phục worker", "Could not restore the worker"],
    ["worker_not_running", "Worker chưa chạy", "Worker is not running"],
    ["unknown_code", "Không thể khôi phục phiên", "Could not restore the session"],
  ];
  vi.spyOn(api, "lostList").mockResolvedValue([{ ...entry("team-lead", "local"), teamLeadId: "team-lead" }]);
  vi.spyOn(api, "teamRestore").mockResolvedValue({ leadId: "team-lead", members: codes.map(([reason], i) => [`member-${i}`, { kind: "NotRestored", reason: reason! }]), queueRestored: 0, queueTotal: 0, messagesDelivered: 0, messagesTotal: 0 });
  renderWithApi(<LostSessions />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục nhóm" }));
  await act(async () => {});
  expect(screen.getAllByRole("listitem").map(row => row.textContent)).toEqual(codes.map(([, viText], i) => `member-${i} · Không khôi phục: ${viText}`));
  act(() => setLanguage("en"));
  expect(screen.getAllByRole("listitem").map(row => row.textContent)).toEqual(codes.map(([, , enText], i) => `member-${i} · Not restored: ${enText}`));
});
