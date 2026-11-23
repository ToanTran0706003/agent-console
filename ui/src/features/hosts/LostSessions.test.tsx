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

afterEach(() => { vi.restoreAllMocks(); setLanguage("vi"); });
const entry = (sessionId: string, hostId = "wsl:test"): LostEntry => ({ sessionId, hostId, teamLeadId: null, reason: "wsl_stopped", foundAt: "2026-11-23T01:02:00Z", conversation: true });
async function setup(count = 1, view: "list" | "sidebar" | "palette" | "panel" = "list") {
  const api = new FakeApi();
  const base = (await api.sessionsList())[0]!;
  const sessions = Array.from({ length: count }, (_, i) => ({ ...base, id: `lost-${i}`, title: `Task ${i}`, host_id: "wsl:test", agent: "claude" as const, team: null }));
  const rows = sessions.map(s => entry(s.id));
  const list = vi.spyOn(api, "lostList").mockImplementation(async () => structuredClone(rows));
  vi.spyOn(api, "lostDismiss").mockImplementation(async ids => { for (const id of ids) { const i = rows.findIndex(r => r.sessionId === id); if (i >= 0) rows.splice(i, 1); } });
  const restore = vi.spyOn(api, "lostRestore");
  renderWithApi(view === "list" ? <LostSessions /> : view === "sidebar" ? <HostsSection /> : view === "panel" ? <HostPanel hostId="wsl:test" name="Ubuntu" onClose={() => {}} /> : <Palette />, api);
  await act(async () => {
    useHosts.setState({ hosts: [{ id: "wsl:test", name: "Ubuntu", distro: "Test", kind: "wsl", enabled: true, target: null, work_root: null }] });
    useSessions.setState({ byId: Object.fromEntries(sessions.map(s => [s.id, s])), loaded: true });
    useProjects.setState({ projects: [{ ...api.seed.projects[0]!, id: base.project_id, name: "Project Test" }] });
  });
  return { api, list, restore, rows };
}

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
  fireEvent.click(screen.getByRole("button", { name: "Khôi phục tất cả" }));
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
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục tất cả" }));
  await act(async () => {});
  expect(restore).toHaveBeenCalledExactlyOnceWith(["lost-0", "lost-1", "lost-2", "lost-3"], false);
  expect(screen.getAllByRole("status").map(s => s.textContent)).toEqual(["Đã khôi phục", "đã còn chạy", "Không khôi phục: host_offline", "Đang chờ"]);
  expect(screen.getAllByRole("article")).toHaveLength(4);
  expect(screen.queryByRole("button", { name: "Mở agent mới trong worktree này" })).toBeNull();
});

// S-UB-2
test("sidebar_refreshes_lost_count_on_state_changes_not_snapshot_samples", async () => {
  const { list, rows } = await setup(2, "sidebar");
  expect(await screen.findByText("Phiên đã mất · 2")).toBeInTheDocument();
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
  expect(screen.queryByText(/Phiên đã mất/)).toBeNull();
});

// S-UB-2
test("palette_has_one_lost_list_entry_and_opens_the_list", async () => {
  await setup(1, "palette");
  act(() => useUi.getState().setPaletteOpen(true));
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "Phiên đã mất" } });
  const options = screen.getAllByRole("option", { name: /^Phiên đã mất ·/ });
  expect(options).toHaveLength(1);
  fireEvent.click(options[0]!);
  expect(await screen.findByRole("article")).toHaveTextContent("Task 0");
  expect(useUi.getState().paletteOpen).toBe(false);
});

// S-UB-5
test("team_report_lists_all_members_counts_and_blocks_discard_without_durable_counts", async () => {
  const api = new FakeApi(teamSeed());
  vi.spyOn(api, "lostList").mockResolvedValue([ { ...entry("team-lead", "local"), teamLeadId: "team-lead", reason: "app_stopped" }, { ...entry("team-w1", "local"), teamLeadId: "team-lead", reason: "app_stopped" } ]);
  const report = vi.spyOn(api, "teamRestore").mockResolvedValue({ leadId: "team-lead", members: [["team-lead", { kind: "Restored" }], ["team-w1", { kind: "NotRestored", reason: "delivery_uncertain" }], ["team-w2", { kind: "Queued" }], ["team-w4", { kind: "LeftStopped" }]], queueRestored: 1, queueTotal: 2, messagesDelivered: 3, messagesTotal: 5 });
  const discard = vi.spyOn(api, "teamPendingDiscard").mockResolvedValue();
  renderWithApi(<LostSessions />, api);
  await act(async () => { await useSessions.getState().load(api); await useHosts.getState().load(api); });
  const lead = (await api.sessionsList()).find(s => s.id === "team-lead")!;
  const row = await screen.findByRole("article", { name: `Nhóm ${lead.title}` });
  expect(screen.getAllByRole("article")).toHaveLength(1);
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
  expect(within(result).queryByRole("button")).toBeNull();
  const dismiss = within(row).getByRole("button", { name: "Bỏ qua" });
  expect(dismiss).toBeDisabled();
  fireEvent.click(dismiss); fireEvent.click(dismiss);
  expect(discard).not.toHaveBeenCalled();
  expect(row).toHaveTextContent("Chưa thể bỏ qua nhóm: chưa đọc được số việc và tin nhắn đã lưu để xác nhận xoá.");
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
  await act(async () => { api.emit("session-changed", useSessions.getState().byId["lost-0"]!); });
  expect(screen.getByRole("region", { name: "Ubuntu · 2" })).toHaveTextContent("Máy đã khởi động lại");
  const other = screen.getByRole("region", { name: "ssh:other · 1" });
  expect(other).toHaveTextContent("WSL đã khởi động lại");
  expect(other).toHaveTextContent("Hội thoại: chưa kiểm tra");
  expect(screen.getByText("Không tìm thấy hội thoại cũ")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Mở agent mới trong worktree này" })).toBeNull();
  act(() => setLanguage("en"));
  expect(screen.getByText("Host restarted")).toBeInTheDocument();
  expect(screen.getByText("Conversation: not checked")).toBeInTheDocument();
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
  await act(async () => { api.emit("session-changed", useSessions.getState().byId["lost-0"]!); });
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
  await act(async () => { api.emit("session-changed", useSessions.getState().byId["lost-0"]!); });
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
  fireEvent.click(await screen.findByRole("button", { name: "Khôi phục tất cả" }));
  await act(async () => {});
  expect(screen.getAllByRole("status").map(row => row.textContent)).toEqual(["Không khôi phục: network unavailable", "Không khôi phục: network unavailable"]);
  expect(screen.getAllByRole("article")).toHaveLength(2);
  expect(screen.getByRole("button", { name: "Khôi phục tất cả" })).toBeEnabled();
});

// S-UB-2
test("dismiss_failure_keeps_the_entry_and_shows_the_error", async () => {
  const { api } = await setup();
  vi.mocked(api.lostDismiss).mockRejectedValueOnce(new Error("ledger unavailable"));
  fireEvent.click(await screen.findByRole("button", { name: "Bỏ qua" }));
  await act(async () => {});
  expect(screen.getByRole("article")).toHaveTextContent("Task 0");
  expect(screen.getByRole("alert")).toHaveTextContent("ledger unavailable");
});
