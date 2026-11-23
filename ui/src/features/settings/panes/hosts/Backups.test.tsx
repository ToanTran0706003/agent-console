import { screen, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { defaultSeed } from "../../../../ipc/seed";
import { renderWithApi } from "../../../../test/render";
import { Backups, restoreCommands } from "./Backups";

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
  await user.click(screen.getByRole("button", { name: "Xoá 1,2 GB?" }));
  expect(remove).toHaveBeenCalledWith("fixture");
});
// S-OPS-6
it("copy restore commands produce the right text for a fixture backup", async () => {
  const { user } = setup();
  await user.click(await screen.findByText(/Ubuntu.*Công việc.*Xem nội dung/));
  await user.click(screen.getByRole("button", { name: /Sao chép lệnh khôi phục/ }));
  expect(await navigator.clipboard.readText()).toBe("git apply 'C:/backups/test/worktree-app/changes.patch'\ngit fetch 'C:/backups/test/worktree-app/repo.bundle' 'HEAD'\ntar -xf 'C:/backups/test/worktree-app/untracked.tar'");
});
// S-OPS-6
it("a backup with a skipped worktree shows Missing and the plain reason", async () => {
  const { user } = setup(true);
  expect(await screen.findByText("Thiếu")).toBeVisible();
  await user.click(screen.getByText(/Ubuntu.*Công việc.*Xem nội dung/));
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
  expect(restoreCommands(backup, 2)).toBe("git apply 'C:/backups/it'\\''s here/worktree-app-2/changes.patch'\ngit fetch 'C:/backups/it'\\''s here/worktree-app-2/repo.bundle' 'HEAD'\ntar -xf 'C:/backups/it'\\''s here/worktree-app-2/untracked.tar'");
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
