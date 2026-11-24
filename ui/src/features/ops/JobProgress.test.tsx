import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import type { OpJob } from "../../bindings/OpJob";
import { JobProgress } from "./JobProgress";

beforeEach(() => { setLanguage("vi"); vi.useFakeTimers(); });
afterEach(() => vi.useRealTimers());
const job: OpJob = { id: "export-1", kind: "distro_export", distro: "Ubuntu", hostId: "wsl:Ubuntu", phase: "running", elapsedS: 2, bytesDone: 1024, error: null, backupId: null };
// S-GL-13
it("uses the host busy code title and explains the filtered blocking state", async () => {
  vi.useRealTimers();
  const api = new FakeApi();
  const session = { ...api.sessions[0]!, id: "busy-session-id", title: "Phiên xuất dữ liệu" };
  vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, phase: "failed",
    error: '[host_busy] ops_busy:{"working":["busy-session-id","unlisted-session-id"],"opRunning":"distro_export","held":true}' }]);
  const { container, user } = renderWithApi(<JobProgress sessions={[session]} />, api);
  const copy = await screen.findByRole("button", { name: "Sao chép chi tiết" });
  expect(container.querySelector(".settings-error strong")?.textContent).toBe("Máy chủ đang bận");
  expect(screen.getByText(/Đang làm: Phiên xuất dữ liệu/)).toBeVisible();
  expect(container).toHaveTextContent("Distro này đang có tác vụ chạy.");
  expect(container).toHaveTextContent("Máy đang bận với một thao tác khác.");
  expect(container).not.toHaveTextContent(/busy-session-id|unlisted-session-id|distro_export/);
  await user.click(copy);
  expect(await navigator.clipboard.readText()).toBe("Máy chủ đang bận\n\n[host_busy] ops_busy");
});

// S-GL-13
it.each(["distro", "ops job"])("uses the missing ops context title for IPC not found: %s", async resource => {
  vi.useRealTimers();
  const api = new FakeApi();
  vi.spyOn(api, "opsJobs").mockRejectedValue(new Error(`[not_found] not found: ${resource}`));
  const { container, user } = renderWithApi(<JobProgress />, api);
  const copy = await screen.findByRole("button", { name: "Sao chép chi tiết" });
  const title = "Không còn tìm thấy distro hoặc tác vụ này. Làm mới danh sách.";
  expect(container.querySelector(".settings-error strong")?.textContent).toBe(title);
  await user.click(copy);
  expect(await navigator.clipboard.readText()).toBe(`${title}\n\n[not_found] not found: ${resource}`);
});

// S-GL-13
it.each(["[process] ", "[host_busy] ops_busy:"])("hides untrusted job diagnostics with prefix %j", async prefix => {
  vi.useRealTimers();
  const api = new FakeApi();
  vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, phase: "failed", error: `${prefix}sk-test-SECRET-123` }]);
  const { container, user } = renderWithApi(<JobProgress />, api);
  const copy = await screen.findByRole("button", { name: "Sao chép chi tiết" });
  expect(container).not.toHaveTextContent("sk-test-SECRET-123");
  await user.click(copy);
  expect(await navigator.clipboard.readText()).not.toContain("sk-test-SECRET-123");
});
// S-OPS-4
it("job progress updates and Huỷ calls opsJobCancel once", async () => {
  const api = new FakeApi();
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
  const cancel = vi.spyOn(api, "opsJobCancel").mockResolvedValue();
  renderWithApi(<JobProgress />, api);
  await act(async () => {});
  expect(screen.getByText(/1,0 KB/)).toBeVisible();
  const button = screen.getByRole("button", { name: /^Huỷ Xuất Ubuntu/ });
  await act(async () => { button.click(); button.click(); });
  expect(cancel).toHaveBeenCalledExactlyOnceWith(job.id);
  expect(screen.getByRole("button", { name: /^Đang huỷ… Xuất Ubuntu/ })).toBeDisabled();
  jobs.mockResolvedValue([{ ...job, phase: "done", elapsedS: 4 }]);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(screen.getByText(/Đã xong ·/)).toBeVisible();
});
// S-OPS-4
it("polling stops on unmount", async () => {
  const api = new FakeApi();
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
  const { unmount } = renderWithApi(<JobProgress />, api);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(jobs).toHaveBeenCalledTimes(2);
  unmount();
  await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
  expect(jobs).toHaveBeenCalledTimes(2);
});

// S-OPS-4
it("polls only while visible and resumes immediately", async () => {
  const api = new FakeApi();
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
  const { rerender } = renderWithApi(<JobProgress visible={false} />, api);
  await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
  expect(jobs).not.toHaveBeenCalled();
  rerender(<JobProgress />);
  await act(async () => {});
  expect(jobs).toHaveBeenCalledOnce();
  Object.defineProperty(document, "hidden", { configurable: true, value: true });
  await act(async () => {
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(3000);
  });
  expect(jobs).toHaveBeenCalledOnce();
  Object.defineProperty(document, "hidden", { configurable: true, value: false });
  await act(async () => { document.dispatchEvent(new Event("visibilitychange")); });
  expect(jobs).toHaveBeenCalledTimes(2);
});

// S-OPS-5
it("failed import says the distro remains registered and results can be dismissed", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, kind: "distro_import", phase: "failed", error: "import_left_registered" }]);
  renderWithApi(<JobProgress />, api);
  await act(async () => {});
  expect(screen.getByText(/Nhập chưa xong/)).toHaveTextContent("App sẽ không tự xoá distro");
  await act(async () => { screen.getByRole("button", { name: /^Ẩn/ }).click(); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(screen.queryByText(/Nhập chưa xong/)).toBeNull();
});

// S-OPS-4
it("completed results expire after ten minutes", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, phase: "done" }]);
  renderWithApi(<JobProgress />, api);
  await act(async () => {});
  expect(screen.getByText(/Đã xong ·/)).toBeVisible();
  await act(async () => { await vi.advanceTimersByTimeAsync(600_000); });
  expect(screen.queryByText(/Đã xong ·/)).toBeNull();
});

// S-OPS-4
it("drops results expired by the backend even when first seen recently", async () => {
  const api = new FakeApi();
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, phase: "done" }]);
  renderWithApi(<JobProgress />, api);
  await act(async () => {});
  expect(screen.getByText(/Đã xong ·/)).toBeVisible();
  jobs.mockResolvedValue([]);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(screen.queryByText(/Đã xong ·/)).toBeNull();
});

// S-OPS-4
it("keeps only phase changes live, humanizes time, and opens the recorded export folder", async () => {
  const api = new FakeApi();
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
  const open = vi.spyOn(api, "openFolder").mockResolvedValue();
  const backups = await api.backupList();
  vi.spyOn(api, "backupList").mockResolvedValue([{ ...backups[0]!, id: "export-backup", path: "C:\\exports\\Ubuntu.tar" }]);
  const { container } = renderWithApi(<JobProgress />, api);
  await act(async () => {});
  const live = screen.getByRole("status");
  const announcement = live.textContent;
  expect(container.querySelector("[aria-live]")).toBeNull();
  jobs.mockResolvedValue([{ ...job, elapsedS: 65 }]);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(screen.getByText(/1 phút 5 giây/)).toBeVisible();
  expect(live.textContent).toBe(announcement);
  jobs.mockResolvedValue([{ ...job, phase: "done", backupId: "export-backup" }]);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(live).toHaveTextContent("Đã xuất xong Ubuntu");
  await act(async () => { screen.getByRole("button", { name: "Mở thư mục" }).click(); });
  expect(open).toHaveBeenCalledExactlyOnceWith("C:\\exports");
});

// S-OPS-4
it("keeps the live node mounted without an empty progress group and ignores viewport intersections", async () => {
  const api = new FakeApi();
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([]);
  const observer = vi.fn();
  vi.stubGlobal("IntersectionObserver", observer);
  try {
    renderWithApi(<JobProgress />, api);
    await act(async () => {});
    expect(screen.getByRole("status")).toBeInTheDocument();
    expect(screen.queryByText("Tiến độ")).toBeNull();
    expect(observer).not.toHaveBeenCalled();
    await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
    expect(jobs).toHaveBeenCalledTimes(2);
  } finally { vi.unstubAllGlobals(); }
});

// S-OPS-4
it("cancelled exports explain removal once without a second op_cancelled error", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, phase: "cancelled", error: "op_cancelled" }]);
  const { container } = renderWithApi(<JobProgress />, api);
  await act(async () => {});
  expect(screen.getByText("Đã huỷ. File xuất dở đã được xoá.")).toBeVisible();
  expect(container.querySelector(".settings-error")).toBeNull();
});

// S-OPS-4
it("opens a drive root as an absolute folder for an export saved there", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, phase: "done", backupId: "root-backup" }]);
  const backups = await api.backupList();
  vi.spyOn(api, "backupList").mockResolvedValue([{ ...backups[0]!, id: "root-backup", path: "C:\\Ubuntu.tar" }]);
  const open = vi.spyOn(api, "openFolder").mockResolvedValue();
  renderWithApi(<JobProgress />, api);
  await act(async () => {});
  await act(async () => { screen.getByRole("button", { name: "Mở thư mục" }).click(); });
  expect(open).toHaveBeenCalledExactlyOnceWith("C:\\");
});
