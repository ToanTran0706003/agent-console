import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { HostHealth } from "../../bindings/HostHealth";
import type { DiskUsage } from "../../bindings/DiskUsage";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { setLanguage } from "../../i18n";
import { HostPanel } from "./HostPanel";
import { HostsSection } from "../sidebar/HostsSection";

const host = { id: "health-host", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: true, target: null, work_root: null } as const;
const health = (): HostHealth => ({ readAtMs: Date.now() - 120000, bootId: null, os: "Ubuntu 24.04 LTS", rebootRequired: true, rebootPackages: ["linux-image", "libc6"], updates: 9, securityUpdates: 3, failedUnits: ["example.service"], disks: [{ mount: "/", free_gb: 12, total_gb: 80 }, { mount: "/data", free_gb: 40, total_gb: 100 }] });
beforeEach(() => { vi.useFakeTimers(); vi.spyOn(document, "hidden", "get").mockReturnValue(false); });
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
async function setup(value: HostHealth | null = health(), state: "running" | "no_data" | "stopped" = "running", rows = false, kind: "wsl" | "ssh" = "wsl", disks: DiskUsage[] = []) {
  const api = new FakeApi();
  api.seed.hosts.push({ ...host, kind });
  api.seed.monitorSnapshots = [{ ...api.seed.monitorSnapshots[0]!, host_id: host.id, health: value, state, disks }];
  const reopen = vi.spyOn(api, "monitorReopen");
  renderWithApi(rows ? <HostsSection /> : <HostPanel hostId={host.id} name={host.name} onClose={() => {}} />, api);
  await act(async () => {
    useHosts.setState({ hosts: [{ ...host, kind }] });
    if (rows) await useSessions.getState().load(api);
  });
  return { api, reopen };
}

function field(label: string) {
  return screen.getByText(label, { selector: "dt" }).nextElementSibling as HTMLElement;
}

// S-UB-6
test.each(["wsl", "ssh"] as const)("every health field and stale age on running %s", async kind => {
  await setup(health(), "running", false, kind);
  expect(field("Hệ điều hành")).toHaveTextContent(/^Ubuntu 24.04 LTS$/);
  expect(within(field("Cần khởi động lại")).getByText("Có", { exact: false })).toBeInTheDocument();
  expect(within(field("Cần khởi động lại")).getAllByRole("listitem").map(row => row.textContent)).toEqual(["linux-image", "libc6"]);
  expect(field("Bản cập nhật").firstChild?.textContent).toBe("9");
  expect(within(field("Dịch vụ lỗi")).getByText("example.service")).toBeInTheDocument();
  for (const text of ["Bảo mật: 3", "Khác: 6", "/ 12/80 GB", "/data 40/100 GB", "Số liệu cũ · 120 giây trước"]) expect(screen.getByText(text)).toBeInTheDocument();
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(screen.getByText("Số liệu cũ · 125 giây trước")).toBeInTheDocument();
});

// S-UB-6
test("None health values show dashes rather than zero", async () => {
  await setup({ ...health(), os: null, rebootRequired: null, updates: null, securityUpdates: null, failedUnits: null, disks: [] });
  const section = screen.getByRole("region", { name: "Sức khoẻ Ubuntu" });
  for (const label of ["Hệ điều hành", "Cần khởi động lại", "Dịch vụ lỗi"]) expect(field(label)).toHaveTextContent(/^—$/);
  expect(field("Bản cập nhật").firstChild?.textContent).toBe("—");
  expect(screen.getByText("Ổ đĩa (trống / tổng)").nextElementSibling).toHaveTextContent(/^—$/);
  expect(within(section).getByText("Bảo mật: —")).toBeInTheDocument();
  expect(within(section).getByText("Khác: —")).toBeInTheDocument();
});

// S-UB-6
test("missing health shows unknown", async () => {
  await setup(null);
  expect(screen.getByRole("region", { name: "Sức khoẻ Ubuntu" })).toHaveTextContent("—");
});

// S-UB-6
test("stopped hosts hide health", async () => {
  await setup(health(), "stopped");
  expect(screen.queryByRole("region", { name: "Sức khoẻ Ubuntu" })).toBeNull();
  expect(screen.getByText("Máy này đã dừng, ứng dụng không tự khởi động nó.")).toBeInTheDocument();
});

// S-UB-6
test("fresh known zero and false values are not unknown", async () => {
  await setup({ ...health(), readAtMs: Date.now(), rebootRequired: false, rebootPackages: [], updates: 0, securityUpdates: 0, failedUnits: [] });
  const section = screen.getByRole("region", { name: "Sức khoẻ Ubuntu" });
  expect(within(section).getByText("Không")).toBeInTheDocument();
  expect(within(section).getByText("Bảo mật: 0")).toBeInTheDocument();
  expect(within(section).getByText("Khác: 0")).toBeInTheDocument();
  expect(within(section).queryByRole("status")).toBeNull();
  expect(within(section).queryByText("—")).toBeNull();
  expect(within(section).queryByText("linux-image")).toBeNull();
});

// S-UB-6
test("other updates stay unknown when security count is missing", async () => {
  await setup({ ...health(), securityUpdates: null });
  expect(screen.getByText("Bảo mật: —")).toBeInTheDocument();
  expect(screen.getByText("Khác: —")).toBeInTheDocument();
});

// S-UB-6
test("known zero and false are displayed without warning badges", async () => {
  await setup({ ...health(), rebootRequired: false, rebootPackages: [], updates: 0, securityUpdates: 0, failedUnits: [] }, "running", true);
  const row = screen.getByRole("button", { name: /Ubuntu.*phiên/ });
  expect(within(row).queryByText("Cần khởi động lại")).toBeNull();
  expect(within(row).queryByText("Bản cập nhật · 0")).toBeNull();
  expect(within(row).queryByText("Dịch vụ lỗi · 0")).toBeNull();
});

// S-UB-6
test.each(["stopped", "no_data"] as const)("Hosts row hides stale health badges when %s", async state => {
  await setup(health(), state, true);
  expect(screen.getByRole("button", { name: /Ubuntu.*phiên/ }).querySelector(".host-row-badges")).toBeNull();
});

// S-UB-6
test("Hosts row hides badges when running with null health", async () => {
  await setup(null, "running", true);
  expect(screen.getByRole("button", { name: /Ubuntu.*phiên/ }).querySelector(".host-row-badges")).toBeNull();
});

// S-UB-6
test("Hosts row hides badges for null health fields", async () => {
  await setup({ ...health(), rebootRequired: null, updates: null, securityUpdates: null, failedUnits: null }, "running", true);
  expect(screen.getByRole("button", { name: /Ubuntu.*phiên/ }).querySelector(".host-row-badges")).toBeNull();
});

// S-UB-6
test.each([null, { ...health(), disks: [] }])("probe disks are shown when health has no disks: %j", async value => {
  await setup(value, "running", false, "wsl", [{ mount: "/probe", free_gb: 25, total_gb: 90 }]);
  expect(screen.getByText("/probe 25/90 GB")).toBeInTheDocument();
});

// S-UB-6
test("Hosts row summarizes health issues and preserves their accessible descriptions", async () => {
  await setup(health(), "running", true);
  const row = screen.getByRole("button", { name: /Ubuntu.*phiên/ });
  for (const text of ["Cần khởi động lại", "Bản cập nhật · 9", "Dịch vụ lỗi · 1"]) {
    expect(row).toHaveAccessibleName(new RegExp(text));
  }
  expect(row.querySelectorAll(".badge-host")).toHaveLength(1);
  expect(row.querySelector(".badge-host")).toHaveTextContent(/^3$/);
  expect(row.querySelectorAll(".badge-host svg")).toHaveLength(1);
});

// S-UB-13
test("no-data card calls monitorReopen and translates to English", async () => {
  const { api, reopen } = await setup(health(), "no_data");
  const noData = api.seed.monitorSnapshots[0]!;
  expect(screen.getByText("Đã kết nối nhưng không có dữ liệu")).toBeInTheDocument();
  act(() => setLanguage("en"));
  expect(screen.getByText("Connected but no data")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Close and reopen" }));
  await act(async () => { await Promise.resolve(); });
  expect(reopen).toHaveBeenCalledExactlyOnceWith(host.id);
  expect(api.seed.monitorSnapshots.some(snapshot => snapshot.host_id === host.id)).toBe(false);
  expect(screen.getByRole("button", { name: "Close and reopen" })).toBeDisabled();
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(screen.queryByRole("region", { name: "Connected but no data" })).toBeNull();
  api.seed.monitorSnapshots = [noData];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(screen.getByRole("button", { name: "Close and reopen" })).toBeEnabled();
});

// S-UB-13
test("accepted reopen stays disabled until timeout while snapshot is still no-data", async () => {
  const { reopen } = await setup(health(), "no_data");
  reopen.mockResolvedValue(undefined);
  const button = screen.getByRole("button", { name: "Đóng và mở lại" });
  fireEvent.click(button);
  await act(async () => { await Promise.resolve(); });
  expect(button).toBeDisabled();
  await act(async () => { await vi.advanceTimersByTimeAsync(29999); });
  expect(button).toBeDisabled();
  fireEvent.click(button);
  expect(reopen).toHaveBeenCalledTimes(1);
  await act(async () => { await vi.advanceTimersByTimeAsync(1); });
  expect(button).toBeEnabled();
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
  expect(screen.getByRole("alert")).toHaveTextContent("Không thể đóng và mở lại");
  act(() => setLanguage("en"));
  expect(screen.getByRole("alert")).toHaveTextContent("Could not close and reopen");
  expect(button).toBeEnabled();
  fireEvent.click(button);
  await act(async () => { await Promise.resolve(); });
  expect(reopen).toHaveBeenCalledTimes(2);
});
