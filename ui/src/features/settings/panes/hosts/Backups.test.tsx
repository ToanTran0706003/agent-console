import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { defaultSeed } from "../../../../ipc/seed";
import { renderWithApi } from "../../../../test/render";
import { Backups, restoreCommands } from "./Backups";
import { useHosts } from "../../../../state/hosts";

beforeEach(() => setLanguage("vi"));
function setup(skipped = false) {
  const seed = defaultSeed();
  seed.backups = [{ id: "fixture", hostId: "wsl:Ubuntu", hostName: "Ubuntu", kind: "work", reason: "manual", path: "C:/backups/test", bytes: 1288490189, complete: true, createdAt: new Date().toISOString(), worktrees: [
    { path: "/work/app", sessionId: null, patchBytes: 10, untrackedFiles: 2, skippedFiles: skipped ? ["big.zip"] : [], bundleCommits: 1, statusSkipped: skipped ? "git_config_unsafe" : null },
  ] }];
  return renderWithApi(<Backups />, new FakeApi(seed));
}
// S-OPS-6
it("delete takes two presses and names the size", async () => {
  const { api, user } = setup();
  const remove = vi.spyOn(api, "backupDelete");
  await user.click(await screen.findByRole("button", { name: /^Xoá/ }));
  expect(remove).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: /^Xoá 1,2 GB\?/ })).toHaveAccessibleName("Xoá 1,2 GB? Ubuntu · Công việc");
  expect(screen.getByRole("button", { name: "Huỷ Ubuntu · Công việc" })).toBeVisible();
  expect(screen.getByText("Bấm Xoá lần nữa để xoá 1,2 GB")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /^Xoá 1,2 GB\?/ }));
  expect(remove).toHaveBeenCalledWith("fixture");
});
// S-OPS-6
it("copy restore commands produce the right text for a fixture backup", async () => {
  const { user } = setup();
  await user.click(await screen.findByText("Xem 1 worktree"));
  await user.click(screen.getByRole("button", { name: /Sao chép lệnh khôi phục/ }));
  expect(await navigator.clipboard.readText()).toBe("git fetch '/mnt/c/backups/test/worktree-app/repo.bundle' HEAD\n# chạy trước git apply: git switch -c <tên-nhánh> FETCH_HEAD\ngit apply '/mnt/c/backups/test/worktree-app/changes.patch'\ntar -xf '/mnt/c/backups/test/worktree-app/untracked.tar'");
});
// S-OPS-6
it("a backup with a skipped worktree shows Missing and the plain reason", async () => {
  const { user } = setup(true);
  expect(await screen.findByText("Thiếu")).toBeVisible();
  expect(screen.getByText("1 worktree không sao lưu được. Không dùng bản này để dừng hay khôi phục.")).toBeVisible();
  await user.click(screen.getByText("Xem 1 worktree"));
  expect(screen.getByText(/Không sao lưu được worktree này/)).toHaveTextContent(/cấu hình.*chạy.*chương trình/);
  expect(screen.getByText("big.zip")).toBeVisible();
  expect(within(screen.getByRole("group", { name: "/work/app" })).queryByRole("button")).toBeNull();
});

// S-OPS-6
it("restore commands quote apostrophes and find basename collisions after skipped statuses", async () => {
  const { api } = setup();
  const backup = (await api.backupList())[0]!;
  backup.path = "C:\\backups\\it's here";
  const worktree = backup.worktrees[0]!;
  backup.worktrees = [{ ...worktree, statusSkipped: "git_config_unsafe" }, worktree, { ...worktree, path: "/other/app" }];
  expect(restoreCommands(backup, 0)).toBe("");
  expect(restoreCommands(backup, 2)).toBe("git fetch '/mnt/c/backups/it'\\''s here/worktree-app-2/repo.bundle' HEAD\n# chạy trước git apply: git switch -c <tên-nhánh> FETCH_HEAD\ngit apply '/mnt/c/backups/it'\\''s here/worktree-app-2/changes.patch'\ntar -xf '/mnt/c/backups/it'\\''s here/worktree-app-2/untracked.tar'");
});

// S-OPS-6
it("empty and failed lists can be retried", async () => {
  const seed = defaultSeed();
  seed.backups = [];
  const api = new FakeApi(seed);
  vi.spyOn(api, "backupList").mockRejectedValueOnce(new Error("backup_manifest_invalid"));
  const { user } = renderWithApi(<Backups />, api);
  expect(await screen.findByRole("alert")).toHaveTextContent("Không đọc được nội dung bản sao lưu");
  await user.click(screen.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByText("Chưa có bản sao lưu nào")).toBeVisible();
});

// S-OPS-6
it("opens the drive root for a distro export stored there", async () => {
  const seed = defaultSeed();
  seed.backups = [{ ...seed.backups![2]!, path: "C:\\Debian.tar" }];
  const api = new FakeApi(seed);
  const open = vi.spyOn(api, "openFolder").mockResolvedValue();
  const { user } = renderWithApi(<Backups />, api);
  await user.click(await screen.findByRole("button", { name: /Mở thư mục Debian/ }));
  expect(open).toHaveBeenCalledWith("C:\\");
});

// S-OPS-6
it("demo backup dates stay relative to now and Missing shows no size", async () => {
  const now = Date.now();
  const clock = vi.spyOn(Date, "now").mockReturnValue(now);
  const seed = defaultSeed();
  clock.mockRestore();
  expect(seed.backups!.map(b => now - Date.parse(b.createdAt))).toEqual([3 * 3600000, 11 * 3600000, 2 * 86400000]);
  renderWithApi(<Backups />, new FakeApi(seed));
  const missing = (await screen.findByText("Thiếu")).closest("section")!;
  expect(within(missing).getByText((_, el) => el?.tagName === "P" && /^Trước khi dừng · \d+ giờ trước$/.test(el.textContent ?? ""))).toBeVisible();
});

// S-OPS-6
it.each(["X:/a/b", "X:\\a\\b"])("SSH keeps Windows backup path %s and explains copying it first", async path => {
  const seed = defaultSeed();
  const backup = { ...seed.backups![0]!, hostId: "ssh:build", path };
  seed.backups = [backup];
  setLanguage("en");
  const { user } = renderWithApi(<Backups />, new FakeApi(seed));
  await user.click(await screen.findByText("View worktrees (2)"));
  expect(screen.getByText(/Copy the backup folder to the host first/)).toBeVisible();
  const commands = restoreCommands(backup, 0);
  expect(commands).toContain(path);
  expect(commands).not.toContain("/mnt/x");
  expect(commands).toContain("# run before git apply: git switch -c <branch-name> FETCH_HEAD");
});

// S-OPS-6
it.each(["X:/a/b", "X:\\a\\b"])("WSL maps Windows backup path %s", async path => {
  const { api } = setup();
  const backup = (await api.backupList())[0]!;
  backup.path = path;
  expect(restoreCommands(backup, 0)).toContain("'/mnt/x/a/b/worktree-app/repo.bundle'");
});

// S-OPS-6
it("copy feedback is per worktree, lasts two seconds and re-announces each press", async () => {
  const seed = defaultSeed();
  seed.backups = [seed.backups![0]!];
  const { user } = renderWithApi(<Backups />, new FakeApi(seed));
  await user.click(await screen.findByText("Xem 2 worktree"));
  const [button, other] = screen.getAllByRole("button", { name: /Sao chép lệnh khôi phục/ });
  expect(button).toBeDefined();
  expect(other).toBeDefined();
  await user.click(button!);
  expect(button).toHaveTextContent("Đã sao chép");
  expect(other).toHaveTextContent("Sao chép lệnh khôi phục");
  const status = await screen.findByText("Đã sao chép lệnh khôi phục.");
  const changes: string[] = [];
  const observer = new MutationObserver(() => changes.push(status.textContent ?? ""));
  observer.observe(status, { childList: true, subtree: true, characterData: true });
  await user.click(button!);
  await waitFor(() => expect(changes).toContain(""));
  await waitFor(() => expect(status).toHaveTextContent("Đã sao chép lệnh khôi phục."));
  observer.disconnect();
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 2100)); });
  expect(button).toHaveTextContent("Sao chép lệnh khôi phục");
});

// S-OPS-6
it("deleting focuses the next backup row and then the group first button", async () => {
  const seed = defaultSeed();
  seed.backups = [seed.backups![0]!, seed.backups![2]!];
  const { user, api } = renderWithApi(<Backups />, new FakeApi(seed));
  await act(async () => useHosts.getState().load(api));
  await user.click(await screen.findByRole("button", { name: "Xoá Ubuntu · Công việc" }));
  await user.click(screen.getByRole("button", { name: /^Xoá .*\? Ubuntu/ }));
  const row = screen.getByRole("region", { name: "Debian · Distro" });
  await waitFor(() => expect(row).toHaveFocus());
  await user.click(within(row).getByRole("button", { name: /^Xoá/ }));
  await user.click(within(row).getByRole("button", { name: /^Xoá .*\?/ }));
  await waitFor(() => expect(screen.getAllByRole("button", { name: /^Sao lưu ngay/ })[0]).toHaveFocus());
});
