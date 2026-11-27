import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Host } from "../../bindings/Host";
import type { WatchdogReport } from "../../bindings/WatchdogReport";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionCard } from "../sidebar/SessionCard";
import { useWatchdog, WatchdogRules, WatchdogSection } from "./Watchdog";

const ssh: Host = { id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" };
const local: Host = { id: "local", kind: "local", name: "Máy này", distro: null, enabled: true, target: null, work_root: null };
const owned = mkSession({ id: "w1", host_id: ssh.id, title: "Sửa build", agent: "codex" });

const proc = (pid: number, comm: string, rssMb: number, cpuPct: number) => ({
  pid, ppid: 1, uid: 1000, startTicks: 4200 + pid, rssMb, cpuPct, elapsedS: 3725, comm, args: `${comm} --big-job`, fingerprint: `fp${pid}`,
});
const report: Omit<WatchdogReport, "hostId"> = {
  ok: true,
  procs: [proc(501, "rustc", 7000, 120), proc(502, "cc1plus", 300, 380), proc(777, "java", 6500, 10)],
  owner: [[501, "w1"], [502, "w1"]],
  findings: [
    { rule: { RamMb: 6144 }, pids: [501], sessionId: "w1", firstSeenMs: 0 },
    { rule: { RamMb: 6144 }, pids: [777], sessionId: null, firstSeenMs: 0 },
  ],
  skipped: 0,
};

beforeEach(() => { useWatchdog.setState({ reports: {} }); });
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); useWatchdog.setState({ reports: {} }); });

async function open(host: Host, seed: Omit<WatchdogReport, "hostId"> = report, api = new FakeApi()) {
  if (!api.seed.hosts.some(h => h.id === host.id)) api.seed.hosts.push(host);
  api.seed.watchdogReport = seed;
  api.seed.sessions.push(owned);
  renderWithApi(<WatchdogSection host={host} />, api);
  await act(async () => { await useSessions.getState().load(api); });
  return api;
}

// S-UB-9
test("a failed scan shows a dash, never 'no findings'", async () => {
  await open(ssh, { ok: false, procs: [], owner: [], findings: [], skipped: 0 });
  expect(await screen.findByText("Không quét được tiến trình trên máy này: —")).toBeInTheDocument();
  expect(screen.queryByText("Không có cảnh báo.")).not.toBeInTheDocument();
});

// S-UB-9
test("an empty scan says there are no findings", async () => {
  await open(ssh, { ...report, findings: [] });
  expect(await screen.findByText("Không có cảnh báo.")).toBeInTheDocument();
});

// S-UB-9, S-UB-10
test("findings show program, pid, user, RAM, CPU, time, rule and owner", async () => {
  await open(ssh);
  const first = await screen.findByRole("group", { name: "rustc · pid 501" });
  expect(first).toHaveTextContent("RAM ≥ 6,0 GB");
  expect(first).toHaveTextContent("thuộc Sửa build (Codex)");
  expect(first).toHaveTextContent("uid 1000");
  expect(first).toHaveTextContent("RAM 6,8 GB");
  expect(first).toHaveTextContent("CPU 120%");
  expect(first).toHaveTextContent("1:02:05");
  expect(screen.getByRole("group", { name: "java · pid 777" })).toHaveTextContent("ngoài ứng dụng");
});

// S-UB-10
test("freezing a session tree names the target and the count, then sends every process of the tree", async () => {
  const api = await open(ssh);
  const act_ = vi.spyOn(api, "watchdogAct");
  const first = await screen.findByRole("group", { name: "rustc · pid 501" });
  fireEvent.click(within(first).getByRole("button", { name: "Đóng băng cả phiên" }));
  expect(act_).not.toHaveBeenCalled();
  const confirm = screen.getByRole("group", { name: "Xác nhận" });
  expect(confirm).toHaveTextContent("Đóng băng phiên Sửa build · 2 tiến trình?");
  fireEvent.click(within(confirm).getByRole("button", { name: "Đóng băng" }));
  await waitFor(() => expect(act_).toHaveBeenCalledWith(ssh.id, {
    kind: "session", session_id: "w1",
    procs: [{ pid: 501, start_ticks: 4701, fingerprint: "fp501" }, { pid: 502, start_ticks: 4702, fingerprint: "fp502" }],
  }, "freeze"));
  expect(await screen.findByRole("status")).toHaveTextContent("Đã gửi tới 2 tiến trình.");
});

// S-UB-10
test("Dừng takes two presses, reports changed processes, and offers Buộc dừng 10 s later only for survivors", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const api = await open(ssh);
  const act_ = vi.spyOn(api, "watchdogAct").mockResolvedValueOnce({ signalled: [777], skipped_changed: [], refused: [], still_alive_after_stop: true })
    .mockResolvedValueOnce({ signalled: [], skipped_changed: [777], refused: [], still_alive_after_stop: null });
  const row = await screen.findByRole("group", { name: "java · pid 777" });
  fireEvent.click(within(row).getByRole("button", { name: "Dừng" }));
  const confirm = screen.getByRole("group", { name: "Xác nhận" });
  expect(confirm).toHaveTextContent("Dừng java (pid 777) · 1 tiến trình?");
  fireEvent.click(within(confirm).getByRole("button", { name: "Dừng" }));
  expect(act_).not.toHaveBeenCalled();
  fireEvent.click(within(confirm).getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(act_).toHaveBeenCalledWith(ssh.id, { kind: "process", pid: 777, start_ticks: 4977, fingerprint: "fp777" }, "stop"));
  expect(screen.queryByRole("button", { name: "Buộc dừng" })).not.toBeInTheDocument();
  await act(async () => { vi.advanceTimersByTime(10_000); });
  fireEvent.click(await screen.findByRole("button", { name: "Buộc dừng" }));
  fireEvent.click(within(screen.getByRole("group", { name: "Xác nhận" })).getByRole("button", { name: "Buộc dừng" }));
  fireEvent.click(within(screen.getByRole("group", { name: "Xác nhận" })).getByRole("button", { name: "Bấm lần nữa để buộc dừng" }));
  await waitFor(() => expect(act_).toHaveBeenLastCalledWith(ssh.id, { kind: "process", pid: 777, start_ticks: 4977, fingerprint: "fp777" }, "force_stop"));
  expect(await screen.findByRole("status")).toHaveTextContent("1 tiến trình đã đổi, bỏ qua.");
});

// S-UB-10
test("processes that changed since the scan are refused and the list is read again", async () => {
  const api = await open(ssh);
  vi.spyOn(api, "watchdogAct").mockRejectedValueOnce(new Error("[watchdog_processes_changed] The processes changed. Review them and try again."));
  const read = vi.spyOn(api, "watchdogReport");
  const row = await screen.findByRole("group", { name: "java · pid 777" });
  fireEvent.click(within(row).getByRole("button", { name: "Đóng băng" }));
  fireEvent.click(within(screen.getByRole("group", { name: "Xác nhận" })).getByRole("button", { name: "Đóng băng" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Tiến trình đã đổi từ lần quét trước. Xem lại danh sách rồi thử lại.");
  await waitFor(() => expect(read).toHaveBeenCalled());
});

// S-UB-10
test("this computer offers Dừng on a session only", async () => {
  const api = new FakeApi();
  const mine = mkSession({ id: "l1", host_id: "local", title: "Cục bộ" });
  api.seed.sessions.push(mine);
  await open(local, { ok: true, procs: [], owner: [], findings: [{ rule: "SessionRam", pids: [], sessionId: "l1", firstSeenMs: 0 }], skipped: 0 }, api);
  const row = await screen.findByRole("group", { name: "Cục bộ" });
  expect(within(row).queryByRole("button", { name: /Đóng băng|Chạy tiếp/ })).not.toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Dừng cả phiên" })).toBeInTheDocument();
});

// S-UB-10
test("a frozen session shows Đã đóng băng on its card", () => {
  renderWithApi(<SessionCard session={mkSession({ watchdog_frozen: true })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByText("Đã đóng băng")).toBeInTheDocument();
});

// S-UB-9
test("the rules editor saves the rules and the per-host off list", async () => {
  const api = new FakeApi();
  api.seed.hosts.push(ssh);
  const save = vi.spyOn(api, "settingsSet");
  renderWithApi(<WatchdogRules />, api);
  await act(async () => { useSettings.getState().set(await api.settingsGet()); useHosts.setState({ hosts: [ssh] }); });
  fireEvent.change(screen.getByLabelText("Ngưỡng cảnh báo RAM (GB)"), { target: { value: "8" } });
  fireEvent.click(screen.getByRole("checkbox", { name: "Nhiều tiến trình biên dịch cùng lúc" }));
  fireEvent.click(screen.getByRole("button", { name: "Lưu luật" }));
  await waitFor(() => expect(save).toHaveBeenCalledWith({ hosts_ops: expect.objectContaining({ watchdog: {
    rules: [{ RamMb: 8192 }, { CpuPctFor: { pct: 350, secs: 120 } }], off_hosts: [],
  } }) }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Theo dõi build-box" }));
  await waitFor(() => expect(save).toHaveBeenLastCalledWith({ hosts_ops: expect.objectContaining({ watchdog: expect.objectContaining({ off_hosts: [ssh.id] }) }) }));
});

// S-UB-9
test("an invalid rule value keeps Lưu luật disabled", async () => {
  const api = new FakeApi();
  renderWithApi(<WatchdogRules />, api);
  await act(async () => { useSettings.getState().set(await api.settingsGet()); });
  fireEvent.change(screen.getByLabelText("Tên chương trình biên dịch"), { target: { value: "rustc, bad name!" } });
  expect(screen.getByRole("button", { name: "Lưu luật" })).toBeDisabled();
});
