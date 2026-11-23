// S-UB-6
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { HostHealth } from "../../bindings/HostHealth";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { useHosts } from "../../state/hosts";
import { setLanguage } from "../../i18n";
import { HostPanel } from "./HostPanel";
import { HostsSection } from "../sidebar/HostsSection";

const host = { id: "health-host", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: true, target: null, work_root: null } as const;
const health = (): HostHealth => ({ readAtMs: Date.now() - 120000, bootId: null, os: "Ubuntu 24.04 LTS", rebootRequired: true, rebootPackages: ["linux-image", "libc6"], updates: 9, securityUpdates: 3, failedUnits: ["example.service"], disks: [{ mount: "/", free_gb: 12, total_gb: 80 }, { mount: "/data", free_gb: 40, total_gb: 100 }] });
beforeEach(() => { vi.useFakeTimers(); vi.spyOn(document, "hidden", "get").mockReturnValue(false); });
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
async function setup(value: HostHealth | null = health(), state: "running" | "no_data" | "stopped" = "running", rows = false, kind: "wsl" | "ssh" = "wsl") {
  const api = new FakeApi();
  api.seed.monitorSnapshots = [{ ...api.seed.monitorSnapshots[0]!, host_id: host.id, health: value, state }];
  const reopen = vi.spyOn(api, "monitorReopen");
  vi.spyOn(api, "lostList").mockResolvedValue([{ sessionId: "lost", hostId: host.id, teamLeadId: null, reason: "host_rebooted", foundAt: "2026-11-23T00:00:00Z", conversation: null }]);
  renderWithApi(rows ? <HostsSection /> : <HostPanel hostId={host.id} name={host.name} onClose={() => {}} />, api);
  await act(async () => { useHosts.setState({ hosts: [{ ...host, kind }] }); });
  return { api, reopen };
}

test.each(["wsl", "ssh"] as const)("every health field and stale age on running %s", async kind => {
  await setup(health(), "running", false, kind);
  for (const text of ["Ubuntu 24.04 LTS", "Cần khởi động lại", "linux-image", "libc6", "example.service", "Bảo mật: 3", "Khác: 6", "/ 12/80 GB", "/data 40/100 GB", "Số liệu cũ · 120 giây trước"]) expect(screen.getByText(text)).toBeInTheDocument();
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(screen.getByText("Số liệu cũ · 125 giây trước")).toBeInTheDocument();
});

test("None health values show dashes rather than zero", async () => {
  await setup({ ...health(), os: null, rebootRequired: null, updates: null, securityUpdates: null, failedUnits: null, disks: [] });
  const section = screen.getByRole("region", { name: "Sức khỏe Ubuntu" });
  expect(within(section).getAllByText("—").length).toBeGreaterThanOrEqual(5);
  expect(within(section).getByText("Bảo mật: —")).toBeInTheDocument();
  expect(within(section).getByText("Khác: —")).toBeInTheDocument();
});

test("missing health shows unknown", async () => {
  await setup(null);
  expect(screen.getByRole("region", { name: "Sức khỏe Ubuntu" })).toHaveTextContent("—");
});

test("stopped hosts hide health", async () => {
  await setup(health(), "stopped");
  expect(screen.queryByRole("region", { name: "Sức khỏe Ubuntu" })).toBeNull();
  expect(screen.getByText("Máy này đã dừng, ứng dụng không tự khởi động nó.")).toBeInTheDocument();
});

test("fresh known zero and false values are not unknown", async () => {
  await setup({ ...health(), readAtMs: Date.now(), rebootRequired: false, rebootPackages: [], updates: 0, securityUpdates: 0, failedUnits: [] });
  const section = screen.getByRole("region", { name: "Sức khỏe Ubuntu" });
  expect(within(section).getByText("Không")).toBeInTheDocument();
  expect(within(section).getByText("Bảo mật: 0")).toBeInTheDocument();
  expect(within(section).getByText("Khác: 0")).toBeInTheDocument();
  expect(within(section).queryByRole("status")).toBeNull();
  expect(within(section).queryByText("—")).toBeNull();
  expect(within(section).queryByText("linux-image")).toBeNull();
});

test("other updates stay unknown when security count is missing", async () => {
  await setup({ ...health(), securityUpdates: null });
  expect(screen.getByText("Bảo mật: —")).toBeInTheDocument();
  expect(screen.getByText("Khác: —")).toBeInTheDocument();
});

test("known zero and false are displayed without warning badges", async () => {
  await setup({ ...health(), rebootRequired: false, rebootPackages: [], updates: 0, securityUpdates: 0, failedUnits: [] }, "running", true);
  const row = screen.getByRole("button", { name: /Ubuntu.*phiên/ });
  expect(within(row).queryByText("Cần khởi động lại")).toBeNull();
  expect(within(row).queryByText("Bản cập nhật · 0")).toBeNull();
  expect(within(row).queryByText("Dịch vụ lỗi · 0")).toBeNull();
});

test("Hosts row shows reboot update failed-unit and lost-count badges", async () => {
  await setup(health(), "running", true);
  const row = screen.getByRole("button", { name: /Ubuntu.*phiên/ });
  for (const text of ["Cần khởi động lại", "Bản cập nhật · 9", "Dịch vụ lỗi · 1", "Phiên đã mất · 1"]) {
    expect(within(row).getByText(text)).toBeInTheDocument();
    expect(row).toHaveAccessibleName(new RegExp(text));
  }
});

// S-UB-13
test("no-data card calls monitorReopen and translates to English", async () => {
  const { reopen } = await setup(health(), "no_data");
  expect(screen.getByText("Đã kết nối nhưng không có dữ liệu")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Đóng và mở lại" }));
  await act(async () => { await Promise.resolve(); });
  expect(reopen).toHaveBeenCalledExactlyOnceWith(host.id);
  act(() => setLanguage("en"));
  expect(screen.getByText("Connected but no data")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Close and reopen" })).toBeInTheDocument();
});

// S-UB-13
test("reopen prevents duplicate requests and allows retry after failure", async () => {
  const { reopen } = await setup(health(), "no_data");
  let fail!: (error: Error) => void;
  reopen.mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }));
  const button = screen.getByRole("button", { name: "Đóng và mở lại" });
  fireEvent.click(button);
  fireEvent.click(button);
  expect(button).toBeDisabled();
  expect(reopen).toHaveBeenCalledTimes(1);
  await act(async () => { fail(new Error("reopen failed")); });
  expect(screen.getByRole("alert")).toHaveTextContent("reopen failed");
  expect(button).toBeEnabled();
  fireEvent.click(button);
  await act(async () => { await Promise.resolve(); });
  expect(reopen).toHaveBeenCalledTimes(2);
});
