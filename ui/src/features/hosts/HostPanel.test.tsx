// S-VM-2
// S-VM-3
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useState } from "react";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { HostPanel } from "./HostPanel";
import { useSessions } from "../../state/sessions";
import { useMonitor } from "../../state/monitor";

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(document, "hidden", "get").mockReturnValue(false);
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
const flush = () => act(async () => { await Promise.resolve(); });

test("CPU history preserves spikes while RAM history keeps bucket averages", async () => {
  const api = new FakeApi();
  const sample = api.seed.monitorSnapshots[0]!.sample!;
  api.seed.monitorHistory.local = Array.from({ length: 720 }, (_, i) => ({ ...sample, cpu_pct: i === 359 ? 100 : 0, ram_used_mb: i % 2 ? sample.ram_total_mb : 0 }));
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  const charts = screen.getAllByRole("img");
  const ys = (chart: HTMLElement) => chart.querySelector("polyline")!.getAttribute("points")!.split(" ").map(point => Number(point.split(",")[1]));
  expect(Math.min(...ys(charts[0]!))).toBe(1);
  expect(Math.min(...ys(charts[1]!))).toBeGreaterThan(1);
});

test("pending history, info and sessions show their own loading copy without an empty state", async () => {
  const api = new FakeApi();
  let history!: (value: typeof api.seed.monitorHistory[string]) => void;
  let info!: (value: typeof api.seed.localHostInfo) => void;
  let sessions!: (value: typeof api.seed.monitorSessions) => void;
  vi.spyOn(api, "monitorHistory").mockImplementation(() => new Promise(resolve => { history = resolve; }));
  vi.spyOn(api, "hostInfo").mockImplementation(() => new Promise(resolve => { info = resolve; }));
  vi.spyOn(api, "monitorSessions").mockImplementation(() => new Promise(resolve => { sessions = resolve; }));
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  expect(screen.queryByText("Chưa có số liệu tài nguyên của phiên.")).toBeNull();
  expect(screen.getByText("Đang tải số liệu tài nguyên của phiên…")).toBeInTheDocument();
  expect(screen.getByText("Đang tải lịch sử…")).toBeInTheDocument();
  expect(screen.getByText("Đang tải thông tin máy…")).toBeInTheDocument();
  await act(async () => { history(api.seed.monitorHistory.local!); info(api.seed.localHostInfo); sessions([]); });
  expect(screen.getByText("Chưa có số liệu tài nguyên của phiên.")).toBeInTheDocument();
  expect(screen.queryByText("Đang tải thông tin máy…")).toBeNull();
});

test("RAM and swap always use GB with one decimal", async () => {
  const api = new FakeApi();
  api.seed.monitorSnapshots[0]!.sample!.ram_used_mb = 1536;
  api.seed.monitorSnapshots[0]!.sample!.ram_total_mb = 32768;
  api.seed.monitorSnapshots[0]!.sample!.swap_used_mb = 0;
  api.seed.monitorSnapshots[0]!.sample!.swap_total_mb = 512;
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  expect(screen.getByText("1,5/32,0 GB")).toBeInTheDocument();
  expect(screen.getByText("0,0/0,5 GB")).toBeInTheDocument();
  expect(screen.getByText("32,0 GB")).toBeInTheDocument();
});

// S-VM-3
test("top sessions use store titles, sort by RAM, exclude other hosts and missing sessions, and cap at five", async () => {
  const api = new FakeApi();
  const base = api.sessions[0]!;
  const sizes = [100, 500, 300, 600, 200, 400, 9999];
  api.seed.monitorSessions = sizes.map((ram_mb, i) => ({ session_id: `usage-${i}`, ram_mb, cpu_pct: i + 0.6, processes: 1 }));
  api.seed.monitorSessions.push({ session_id: "deleted", ram_mb: 99999, cpu_pct: 99, processes: 1 });
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  act(() => sizes.forEach((_, i) => useSessions.getState().upsert({ ...base, id: `usage-${i}`, title: `Store title ${i}`, host_id: i === 6 ? "wsl:Ubuntu" : "local" })));
  await flush();
  const list = screen.getByRole("list", { name: "Phiên dùng nhiều RAM nhất" });
  const rows = within(list).getAllByRole("listitem");
  expect(rows).toHaveLength(5);
  expect(rows.map(row => row.textContent)).toEqual([
    "Store title 3CPU 4% · RAM 600 MB", "Store title 1CPU 2% · RAM 500 MB",
    "Store title 5CPU 6% · RAM 400 MB", "Store title 2CPU 3% · RAM 300 MB",
    "Store title 4CPU 5% · RAM 200 MB",
  ]);
  act(() => useSessions.getState().upsert({ ...base, id: "usage-3", host_id: "local", title: "Renamed in store" }));
  expect(rows[0]).toHaveTextContent("Renamed in store");
});

// S-VM-3
test("empty local usage shows a short empty state", async () => {
  const api = new FakeApi();
  api.seed.monitorSessions = [];
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  expect(screen.getByText("Chưa có số liệu tài nguyên của phiên.")).toBeInTheDocument();
  expect(screen.queryByRole("list", { name: "Phiên dùng nhiều RAM nhất" })).toBeNull();
});

// S-VM-3
test("remote host has no top sessions section", async () => {
  const api = new FakeApi();
  const hostId = "wsl:Ubuntu-22.04";
  api.seed.monitorSnapshots = [{ ...api.seed.monitorSnapshots[0]!, host_id: hostId, state: "running" }];
  api.seed.monitorSessions = [{ session_id: "remote", ram_mb: 512, cpu_pct: 10, processes: 1 }];
  renderWithApi(<HostPanel hostId={hostId} name="Ubuntu" onClose={() => {}} />, api);
  act(() => {
    useSessions.getState().upsert({ ...api.sessions[0]!, id: "remote", host_id: hostId });
    useMonitor.setState({ sessions: { remote: api.seed.monitorSessions[0]! } });
  });
  await flush();
  expect(screen.getByRole("heading", { name: "Ổ đĩa (trống / tổng)" })).toBeInTheDocument();
  expect(screen.queryByRole("list", { name: "Phiên dùng nhiều RAM nhất" })).toBeNull();
  expect(screen.queryByText("Phiên dùng nhiều RAM nhất")).toBeNull();
  expect(screen.queryByText("Chưa có số liệu tài nguyên của phiên.")).toBeNull();
});

// S-VM-3
test("per-core bars, all disks, rates, uptime, local info and history on open", async () => {
  const api = new FakeApi();
  const snapshot = api.seed.monitorSnapshots[0]!;
  snapshot.per_core = [12, 34, 56];
  snapshot.net_rx_bps = 1024;
  snapshot.net_tx_bps = null;
  snapshot.uptime_s = 90060;
  const history = vi.spyOn(api, "monitorHistory");
  const info = vi.spyOn(api, "hostInfo");
  const watch = vi.spyOn(api, "monitorWatch");
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  const panel = screen.getByRole("dialog", { name: "Desktop" });
  expect(within(panel).getAllByRole("meter")).toHaveLength(3);
  expect(within(panel).getByText("C: 180/512 GB")).toBeInTheDocument();
  expect(within(panel).getByText("D: 650/1.024 GB")).toBeInTheDocument();
  expect(panel).toHaveTextContent("1 KB/s");
  expect(panel).toHaveTextContent("1 ngày 1 giờ 1 phút");
  expect(panel).toHaveTextContent(api.seed.localHostInfo.os);
  expect(panel).toHaveTextContent("Máy thật");
  expect(within(panel).getAllByRole("img")).toHaveLength(2);
  expect(history).toHaveBeenCalledWith("local");
  expect(info).toHaveBeenCalledWith("local");
  expect(watch).not.toHaveBeenCalled();
});

// S-VM-7
test("remote lease renews while visible and stops on close; remote skips hostInfo", async () => {
  const api = new FakeApi();
  const watch = vi.spyOn(api, "monitorWatch");
  const info = vi.spyOn(api, "hostInfo");
  const history = vi.spyOn(api, "monitorHistory");
  function Panel() {
    const [open, setOpen] = useState(true);
    return open ? <HostPanel hostId="wsl:Ubuntu-22.04" name="Ubuntu" onClose={() => setOpen(false)} /> : null;
  }
  renderWithApi(<Panel />, api);
  await flush();
  expect(watch).toHaveBeenCalledWith("wsl:Ubuntu-22.04");
  expect(history).toHaveBeenCalledWith("wsl:Ubuntu-22.04");
  expect(info).not.toHaveBeenCalled();
  await act(async () => { await vi.advanceTimersByTimeAsync(20000); });
  expect(watch).toHaveBeenCalledTimes(2);
  act(() => api.emit("window-visible", false));
  watch.mockClear();
  await act(async () => { await vi.advanceTimersByTimeAsync(40000); });
  expect(watch).not.toHaveBeenCalled();
  act(() => api.emit("window-visible", true));
  expect(watch).toHaveBeenCalledTimes(1);
  vi.spyOn(document, "hidden", "get").mockReturnValue(true);
  fireEvent(document, new Event("visibilitychange"));
  watch.mockClear();
  await act(async () => { await vi.advanceTimersByTimeAsync(40000); });
  expect(watch).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Đóng" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  vi.spyOn(document, "hidden", "get").mockReturnValue(false);
  fireEvent(document, new Event("visibilitychange"));
  await act(async () => { await vi.advanceTimersByTimeAsync(40000); });
  expect(watch).not.toHaveBeenCalled();
});

test("disk free and total round to one decimal", async () => {
  const api = new FakeApi();
  api.seed.monitorSnapshots[0]!.disks = [{ mount: "C:", free_gb: 178.123, total_gb: 512.678 }];
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  expect(screen.getByText("C: 178,1/512,7 GB")).toBeInTheDocument();
});

// S-VM-5
test("local info includes kernel, WSL limits and Docker engine resources when present", async () => {
  const api = new FakeApi();
  api.seed.localHostInfo.kernel = "test-kernel";
  api.seed.localHostInfo.wslconfig = { memory_mb: 8192, processors: 4, swap_mb: 2048, networking_mode: null, localhost_forwarding: null };
  api.seed.localHostInfo.docker = { engine_cpus: 6, engine_mem_mb: 4096, containers: [] };
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  for (const [label, value] of [["Kernel", "test-kernel"], ["Bộ nhớ .wslconfig", "8,0 GB"], ["Bộ xử lý .wslconfig", "4"], ["Swap .wslconfig", "2,0 GB"], ["CPU Docker engine", "6"], ["Bộ nhớ Docker engine", "4,0 GB"]]) {
    expect(screen.getByText(label!).nextElementSibling).toHaveTextContent(value!);
  }
});

test.each([[0, "0 B/s"], [512, "512 B/s"], [1048576, "1 MB/s"], [null, "—"]] as const)("network rate %s formats as %s", async (value, expected) => {
  const api = new FakeApi();
  api.seed.monitorSnapshots[0]!.net_rx_bps = value;
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  const term = screen.getByText("Mạng nhận");
  expect(term.nextElementSibling).toHaveTextContent(expected);
});

// S-VM-2
test("stopped host suppresses even stale CPU, disks and history numbers", async () => {
  const api = new FakeApi();
  api.seed.monitorSnapshots[0]!.state = "stopped";
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  const panel = screen.getByRole("dialog");
  expect(panel).toHaveTextContent("Máy này đã dừng, ứng dụng không tự khởi động nó.");
  expect(within(panel).queryByRole("meter")).toBeNull();
  expect(within(panel).queryByRole("img")).toBeNull();
  expect(panel).not.toHaveTextContent(/CPU|GB|%/);
});

test.each(["unknown", "unreachable"] as const)("%s host suppresses stale numbers", async state => {
  const api = new FakeApi();
  api.seed.monitorSnapshots[0]!.state = state;
  renderWithApi(<HostPanel hostId="local" name="Desktop" onClose={() => {}} />, api);
  await flush();
  expect(screen.getByRole("dialog")).toHaveTextContent("Không đọc được số liệu của máy này.");
  expect(screen.queryByRole("meter")).toBeNull();
});
