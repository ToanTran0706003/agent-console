import { act, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, expect, it, vi } from "vitest";
import type { OpJob } from "../../bindings/OpJob";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { HostPanel } from "./HostPanel";

afterEach(() => vi.restoreAllMocks());

const ssh = { id: "ssh:build-box", kind: "ssh" as const, name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" };

async function setup(change?: (api: FakeApi) => void, host: { id: string; name: string } = { id: "wsl:Ubuntu", name: "Ubuntu" }, strict = false) {
  const api = new FakeApi();
  api.seed.hosts.find(h => h.id === "wsl:Ubuntu")!.work_root = "/home/demo/work";
  api.seed.monitorSnapshots.find(h => h.host_id === "wsl:Ubuntu")!.state = "running";
  api.seed.dirtyBackupHosts = []; // no unsaved work unless a test says so: no backup step
  change?.(api);
  const scan = vi.spyOn(api, "diskScan");
  const cleanup = vi.spyOn(api, "diskCleanup");
  const panel = <HostPanel hostId={host.id} name={host.name} onClose={() => {}} />;
  const result = renderWithApi(strict ? <StrictMode>{panel}</StrictMode> : panel, api);
  await act(async () => { await useHosts.getState().load(api); await useSessions.getState().load(api); });
  await result.user.click(await screen.findByRole("tab", { name: "Đĩa" }));
  return { ...result, api, scan, cleanup };
}

async function scanned(user: Awaited<ReturnType<typeof setup>>["user"]) {
  await user.click(screen.getByRole("button", { name: "Quét" }));
  return screen.findByRole("group", { name: "Có thể dọn" });
}

async function pickAndOpen(user: Awaited<ReturnType<typeof setup>>["user"]) {
  const cleanable = await scanned(user);
  await user.click(within(cleanable).getByRole("checkbox", { name: /\/home\/demo\/\.cache$/ }));
  await user.click(within(cleanable).getByRole("checkbox", { name: /\/home\/demo\/\.npm\/_cacache$/ }));
  await user.click(screen.getByRole("button", { name: "Dọn dẹp…" }));
  return screen.findByRole("alertdialog", { name: "Dọn dẹp 2 mục?" });
}

// S-OPS-12
it("opening the Đĩa tab scans nothing; it notes the WSL disk and offers Quét", async () => {
  const { scan } = await setup();
  expect(screen.getByRole("button", { name: "Quét" })).toBeEnabled();
  expect(screen.getByText(/Windows chỉ lấy lại dung lượng/)).toBeVisible();
  expect(scan).not.toHaveBeenCalled();
  expect(screen.queryByRole("checkbox")).toBeNull();
});

// S-OPS-12
it("an SSH host gets the tab without the WSL note", async () => {
  await setup(api => { api.seed.hosts.push(ssh); }, { id: ssh.id, name: ssh.name });
  expect(screen.getByRole("button", { name: "Quét" })).toBeInTheDocument();
  expect(screen.queryByText(/Windows chỉ lấy lại dung lượng/)).toBeNull();
});

// S-OPS-12
it("Quét lists the biggest folders with their sessions; only cleanable items have a checkbox", async () => {
  const { user, scan } = await setup();
  const cleanable = await scanned(user);
  expect(scan).toHaveBeenCalledWith("wsl:Ubuntu");
  const top = screen.getByRole("list", { name: "Thư mục lớn nhất" });
  const rows = within(top).getAllByRole("listitem");
  expect(rows).toHaveLength(6);
  expect(rows[0]).toHaveTextContent("/home/demo/work/ticket-12");
  expect(rows[0]).toHaveTextContent("6,0 GB");
  expect(rows[0]).toHaveTextContent("TICKET-12 Duplicate gift line");
  expect(within(top).queryByRole("checkbox")).toBeNull();
  expect(within(rows[3]!).getByRole("button", { name: "Sao chép đường dẫn /home/demo/.cache" })).toBeVisible();
  expect(within(rows[3]!).getByRole("button", { name: "Terminal nhanh · /home/demo/.cache" })).toBeVisible();
  expect(within(cleanable).getAllByRole("checkbox")).toHaveLength(4);
  expect(within(cleanable).getByRole("checkbox", { name: /\/home\/demo\/\.cache$/ })).not.toBeChecked();
  expect(cleanable).toHaveTextContent("Bộ nhớ đệm npm");
  expect(cleanable).toHaveTextContent("Tổng 7,9 GB");
  expect(screen.getByRole("button", { name: "Dọn dẹp…" })).toBeDisabled();
});

// S-OPS-13
it("Dọn dẹp lists exactly the picked items and sends their total on the second press", async () => {
  const { user, cleanup } = await setup();
  const dialog = await pickAndOpen(user);
  const items = within(within(dialog).getByRole("list")).getAllByRole("listitem");
  expect(items).toHaveLength(2);
  expect(items[0]).toHaveTextContent("/home/demo/.cache");
  expect(items[0]).toHaveTextContent("2,1 GB");
  expect(items[1]).toHaveTextContent("/home/demo/.npm/_cacache");
  expect(items[1]).toHaveTextContent("870,4 MB");
  expect(dialog).toHaveTextContent("Tổng: 2,9 GB");
  expect(dialog).not.toHaveTextContent("/home/demo/work/ticket-12/target");
  await user.click(within(dialog).getByRole("button", { name: "Xoá 2,9 GB" }));
  expect(cleanup).not.toHaveBeenCalled();
  await user.click(within(dialog).getByRole("button", { name: "Bấm lần nữa để xoá 2,9 GB" }));
  await waitFor(() => expect(cleanup).toHaveBeenCalledWith("wsl:Ubuntu",
    [{ path: "/home/demo/.cache", category: "user_cache" }, { path: "/home/demo/.npm/_cacache", category: "npm_cache" }], 3093298, null));
});

// S-OPS-13
it("with unsaved work the backup step runs first and the cleanup gets its backup", async () => {
  const { user, cleanup } = await setup(api => { api.seed.dirtyBackupHosts = ["wsl:Ubuntu"]; });
  const dialog = await pickAndOpen(user);
  expect(within(dialog).getByRole("checkbox", { name: "Sao lưu công việc trước" })).toBeChecked();
  await user.click(within(dialog).getByRole("button", { name: "Sao lưu rồi xoá 2,9 GB" }));
  expect(cleanup).not.toHaveBeenCalled();
  await user.click(within(dialog).getByRole("button", { name: "Bấm lần nữa để sao lưu và xoá 2,9 GB" }));
  await waitFor(() => expect(cleanup).toHaveBeenCalledWith("wsl:Ubuntu", expect.any(Array), 3093298, expect.any(String)));
});

// S-OPS-13
it("the report names what was deleted, what was skipped and why, and the space freed; the scan is used up", async () => {
  const { user, api } = await setup();
  vi.spyOn(api, "diskCleanup").mockResolvedValue({ hostId: "wsl:Ubuntu", complete: true,
    deleted: [{ path: "/home/demo/.cache", kb: 2202009, category: "user_cache", sessionId: null }],
    skipped: [{ item: { path: "/home/demo/.npm/_cacache", kb: 891289, category: "npm_cache", sessionId: null }, reason: "link" }], freedKb: 2202009 });
  const dialog = await pickAndOpen(user);
  await user.click(within(dialog).getByRole("button", { name: "Xoá 2,9 GB" }));
  await user.click(within(dialog).getByRole("button", { name: "Bấm lần nữa để xoá 2,9 GB" }));
  const report = await screen.findByRole("region", { name: "Kết quả dọn dẹp" });
  expect(report).toHaveTextContent("Đã xoá 1 mục, giải phóng 2,1 GB.");
  expect(report).toHaveTextContent("/home/demo/.npm/_cacache");
  expect(report).toHaveTextContent("có liên kết tượng trưng trên đường dẫn");
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(screen.getByRole("button", { name: "Quét lại" })).toBeVisible();
});

// S-OPS-13
it("the result arrives under StrictMode too (development mounts every effect twice)", async () => {
  const { user } = await setup(undefined, undefined, true);
  const dialog = await pickAndOpen(user);
  await user.click(within(dialog).getByRole("button", { name: "Xoá 2,9 GB" }));
  await user.click(within(dialog).getByRole("button", { name: "Bấm lần nữa để xoá 2,9 GB" }));
  expect(await screen.findByRole("region", { name: "Kết quả dọn dẹp" })).toHaveTextContent("Đã xoá 2 mục, giải phóng 2,9 GB.");
});

// S-OPS-13
it("a refusal says why and keeps the dialog open", async () => {
  const { user, api } = await setup();
  vi.spyOn(api, "diskCleanup").mockRejectedValue(new Error("[conflict] cleanup_scan_stale"));
  const dialog = await pickAndOpen(user);
  await user.click(within(dialog).getByRole("button", { name: "Xoá 2,9 GB" }));
  await user.click(within(dialog).getByRole("button", { name: "Bấm lần nữa để xoá 2,9 GB" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("Kết quả quét đã cũ hơn 10 phút hoặc đã dùng. Quét lại rồi chọn lại.");
});

// S-OPS-12
it("a partial scan says so and shows what it found; a failed scan says so", async () => {
  const { user, api } = await setup();
  vi.spyOn(api, "diskReport").mockResolvedValue({ hostId: "wsl:Ubuntu", ok: true, complete: false, scannedAt: new Date().toISOString(),
    top: [{ path: "/home/demo/work/uat-95", kb: 3355443, category: null, sessionId: "s-wait" }], cleanable: [], cleanableKb: 0 });
  await user.click(screen.getByRole("button", { name: "Quét" }));
  expect(await screen.findByText("Quét không xong trong thời gian cho phép; đây là phần đã tìm được.")).toBeVisible();
  expect(screen.getByRole("list", { name: "Thư mục lớn nhất" })).toHaveTextContent("/home/demo/work/uat-95");
  vi.spyOn(api, "diskScan").mockResolvedValue({ id: "j-failed", kind: "disk_scan", hostId: "wsl:Ubuntu", distro: null, phase: "failed", bytesDone: null, elapsedS: 3, error: "op_disk_scan_failed", backupId: null });
  vi.spyOn(api, "diskReport").mockResolvedValue({ hostId: "wsl:Ubuntu", ok: false, complete: false, scannedAt: new Date().toISOString(), top: [], cleanable: [], cleanableKb: 0 });
  await user.click(screen.getByRole("button", { name: "Quét lại" }));
  expect(await screen.findByText("Không quét được máy. Kiểm tra kết nối rồi quét lại.")).toBeVisible();
});

// S-OPS-12
it("a running scan shows its progress and Huỷ cancels its job", async () => {
  const { user, api } = await setup();
  const job: OpJob = { id: "j-run", kind: "disk_scan", hostId: "wsl:Ubuntu", distro: null, phase: "running", bytesDone: null, elapsedS: 4, error: null, backupId: null };
  vi.spyOn(api, "diskScan").mockImplementation(async () => { (api.seed.opsJobs ??= []).push(job); return structuredClone(job); });
  const cancel = vi.spyOn(api, "opsJobCancel");
  await user.click(screen.getByRole("button", { name: "Quét" }));
  expect(await screen.findByText(/Đang quét/)).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Huỷ quét" }));
  expect(cancel).toHaveBeenCalledWith("j-run");
});

// S-OPS-12
it("a refused scan says why", async () => {
  const { user, api } = await setup();
  vi.spyOn(api, "diskScan").mockRejectedValue(new Error("[invalid] disk_scan_work_root"));
  await user.click(screen.getByRole("button", { name: "Quét" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Máy chưa có thư mục làm việc hợp lệ.");
});

// S-OPS-13
it("Terminal nhanh opens a terminal in that folder, the path quoted for the shell", async () => {
  const { user, api } = await setup(api => {
    api.seed.diskScans!["wsl:Ubuntu"]!.top.push({ path: "/home/demo/it's here", kb: 1024, category: null, sessionId: null });
  });
  const open = vi.spyOn(api, "hostQuickTerminal");
  const write = vi.spyOn(api, "ptyWrite");
  await scanned(user);
  await user.click(screen.getByRole("button", { name: "Terminal nhanh · /home/demo/it's here" }));
  await waitFor(() => expect(open).toHaveBeenCalled());
  const key = await open.mock.results[0]!.value;
  await waitFor(() => expect(write).toHaveBeenCalledWith(key, "cd '/home/demo/it'\\''s here'\r"));
});
