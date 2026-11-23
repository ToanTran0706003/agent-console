import { useRef, useState } from "react";
import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { renderWithApi } from "../../test/render";
import type { OpJob } from "../../bindings/OpJob";
import { BackupStep, type BackupStepHandle } from "./BackupStep";
import { Modal } from "../../ui/Modal";

beforeEach(() => setLanguage("vi"));
const job: OpJob = { id: "job", kind: "backup", hostId: "wsl:Ubuntu", distro: null, phase: "running", bytesDone: 0, elapsedS: 0, error: null, backupId: "backup" };
function setup(need: "none" | "offered" | "required" = "offered", distro: string | null = "Ubuntu") {
  const api = new FakeApi(defaultSeed());
  vi.spyOn(api, "backupNeed").mockResolvedValue(need);
  vi.spyOn(api, "backupCreate").mockResolvedValue(job);
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
  vi.spyOn(api, "backupList").mockResolvedValue([{ id: "backup", hostId: "wsl:Ubuntu", hostName: "Ubuntu", kind: "work", reason: "before_stop", path: "C:/backup", bytes: 1, complete: true, createdAt: new Date().toISOString(), worktrees: [] }]);
  const action = vi.fn().mockResolvedValue(undefined);
  function Harness() {
    const ref = useRef<BackupStepHandle>(null);
    const [open, setOpen] = useState(true);
    return open && <Modal title="Test" onClose={() => { if (ref.current?.requestClose()) setOpen(false); }}><BackupStep ref={ref} hostId="wsl:Ubuntu" distro={distro ?? undefined} action="distro_stop" />
      <button onClick={() => void ref.current?.execute(action)}>Confirm</button>
      <button onClick={() => ref.current?.requestClose()}>Close</button></Modal>;
  }
  return { ...renderWithApi(<Harness />, api), action, jobs };
}
// S-OPS-7
it("default on only when offered/dirty", async () => {
  const view = setup();
  expect(await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" })).toBeChecked();
  view.unmount();
  const clean = setup("none");
  await waitFor(() => expect(clean.api.backupNeed).toHaveBeenCalled());
  expect(screen.queryByRole("checkbox")).toBeNull();
  await clean.user.click(screen.getByText("Confirm"));
  expect(clean.action).toHaveBeenCalledWith(null);
});
// S-OPS-7
it("distro export default off and only for WSL", async () => {
  const view = setup();
  expect(await screen.findByRole("checkbox", { name: "Xuất toàn bộ distro" })).not.toBeChecked();
  view.unmount();
  setup("offered", null);
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  expect(screen.queryByRole("checkbox", { name: "Xuất toàn bộ distro" })).toBeNull();
});

// S-OPS-7
it("checkboxes explain the work and whole-system tradeoffs", async () => {
  setup();
  const work = await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  expect(work).toHaveAccessibleDescription("Có thay đổi chưa commit hoặc commit chưa đẩy lên remote. Sao lưu để không mất.");
  expect(screen.getByRole("checkbox", { name: "Xuất toàn bộ distro" })).toHaveAccessibleDescription("Chậm và nặng (có thể vài GB). Dùng khi cần giữ cả hệ thống.");
});

// S-OPS-7
it("onPlan follows need, work and distro export choices", async () => {
  const api = new FakeApi(defaultSeed());
  vi.spyOn(api, "backupNeed").mockResolvedValueOnce("offered").mockResolvedValue("none");
  const onPlan = vi.fn();
  const { user, rerender } = renderWithApi(<BackupStep hostId="wsl:Ubuntu" distro="Ubuntu" action="distro_stop" onPlan={onPlan} />, api);
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await waitFor(() => expect(onPlan).toHaveBeenLastCalledWith(true));
  await user.click(screen.getByRole("checkbox", { name: "Sao lưu công việc trước" }));
  await waitFor(() => expect(onPlan).toHaveBeenLastCalledWith(false));
  await user.click(screen.getByRole("checkbox", { name: "Xuất toàn bộ distro" }));
  await waitFor(() => expect(onPlan).toHaveBeenLastCalledWith(true));
  rerender(<BackupStep hostId="wsl:Debian" distro="Debian" action="distro_stop" onPlan={onPlan} />);
  await waitFor(() => {
    expect(onPlan).toHaveBeenLastCalledWith(false);
    expect(screen.queryByRole("checkbox")).toBeNull();
  });
});

// S-OPS-7
it("backup_has_skipped with no backup made explains the refusal and requires an explicit skip", async () => {
  const { user, action, api } = setup();
  action.mockRejectedValueOnce(new Error("backup_has_skipped"));
  await user.click(await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" }));
  await user.click(screen.getByText("Confirm"));
  expect(action).toHaveBeenCalledWith(null);
  expect(api.backupCreate).not.toHaveBeenCalled();
  expect(await screen.findByRole("alert")).toHaveTextContent("Chưa tạo bản sao lưu. Máy từ chối thao tác vì bản sao lưu có worktree bị bỏ qua. Sao lưu lại hoặc chọn bỏ qua sao lưu.");
  await user.click(screen.getByText("Confirm"));
  expect(action).toHaveBeenCalledTimes(1);
  await user.click(screen.getByRole("button", { name: "Bỏ qua sao lưu và dừng" }));
  expect(action).toHaveBeenCalledTimes(2);
});
// S-OPS-7
it("the action waits for the job and receives the backup id", async () => {
  const { user, action, jobs } = setup();
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await user.click(screen.getByText("Confirm"));
  expect(action).not.toHaveBeenCalled();
  jobs.mockResolvedValue([{ ...job, phase: "done" }]);
  await waitFor(() => expect(action).toHaveBeenCalledWith("backup"), { timeout: 2500 });
});
// S-OPS-7
it("a failed backup stops the action and skip needs its own press", async () => {
  const { api, user, action } = setup();
  vi.spyOn(api, "backupCreate").mockRejectedValue(new Error("op_backup_status_failed"));
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await user.click(screen.getByText("Confirm"));
  expect(action).not.toHaveBeenCalled();
  await user.click(await screen.findByRole("button", { name: "Bỏ qua sao lưu và dừng" }));
  expect(action).toHaveBeenCalledWith(null);
});
// S-OPS-7
it("a backup with a skipped worktree is never passed", async () => {
  const { api, user, action } = setup();
  const backups = await api.backupList();
  backups[0]!.worktrees = [{ path: "/work/unsafe", sessionId: null, patchBytes: 0, untrackedFiles: 0, skippedFiles: [], bundleCommits: 0, statusSkipped: "git_config_unsafe" }];
  vi.spyOn(api, "backupList").mockResolvedValue(backups);
  vi.spyOn(api, "backupCreate").mockResolvedValue({ ...job, phase: "done" });
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await user.click(screen.getByText("Confirm"));
  expect(await screen.findByText(/\/work\/unsafe/)).toBeVisible();
  expect(action).not.toHaveBeenCalled();
});
// S-OPS-7
it("Escape during a running backup asks before cancelling", async () => {
  const { api, user, action } = setup();
  const cancel = vi.spyOn(api, "opsJobCancel").mockResolvedValue();
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await user.click(screen.getByText("Confirm"));
  await user.keyboard("{Escape}");
  expect(screen.getByRole("dialog")).toBeVisible();
  expect(await screen.findByText("Huỷ sao lưu?")).toBeVisible();
  expect(cancel).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Huỷ sao lưu" }));
  expect(cancel).toHaveBeenCalledWith("job");
  expect(action).not.toHaveBeenCalled();
});

// S-OPS-7
it("required backup cannot be unchecked or skipped after failure", async () => {
  const { api, user, action } = setup("required");
  vi.spyOn(api, "backupCreate").mockRejectedValue(new Error("op_backup_failed"));
  expect(await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" })).toBeDisabled();
  await user.click(screen.getByText("Confirm"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Sao lưu không hoàn tất");
  expect(screen.queryByRole("button", { name: "Bỏ qua sao lưu và dừng" })).toBeNull();
  expect(action).not.toHaveBeenCalled();
});

// S-OPS-7
it("export also waits and only the work backup id is passed", async () => {
  const { api, user, action } = setup();
  vi.spyOn(api, "backupCreate").mockResolvedValue({ ...job, phase: "done" });
  const exp = vi.spyOn(api, "wslExport").mockResolvedValue({ ...job, id: "export", backupId: "distro-backup", kind: "distro_export" });
  const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([{ ...job, id: "export", kind: "distro_export" }]);
  await user.click(await screen.findByRole("checkbox", { name: "Xuất toàn bộ distro" }));
  await user.click(screen.getByText("Confirm"));
  expect(exp).toHaveBeenCalledWith("Ubuntu", null);
  expect(action).not.toHaveBeenCalled();
  jobs.mockResolvedValue([{ ...job, id: "export", phase: "done", backupId: "distro-backup", kind: "distro_export" }]);
  await waitFor(() => expect(action).toHaveBeenCalledWith("backup"), { timeout: 2500 });
});

// S-OPS-7
it("an unchecked offered backup proceeds without creating a backup", async () => {
  const { api, user, action } = setup();
  await user.click(await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" }));
  await user.click(screen.getByText("Confirm"));
  expect(api.backupCreate).not.toHaveBeenCalled();
  expect(action).toHaveBeenCalledWith(null);
});

// S-OPS-7
it("skipped big files do not make a fully backed up worktree unusable", async () => {
  const { api, user, action } = setup();
  const backups = await api.backupList();
  backups[0]!.worktrees = [{ path: "/work/app", sessionId: null, patchBytes: 5, untrackedFiles: 1, skippedFiles: ["big.zip"], bundleCommits: 1, statusSkipped: null }];
  vi.spyOn(api, "backupList").mockResolvedValue(backups);
  vi.spyOn(api, "backupCreate").mockResolvedValue({ ...job, phase: "done" });
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await user.click(screen.getByText("Confirm"));
  expect(action).toHaveBeenCalledWith("backup");
});

// S-OPS-7
it("a core backup_has_skipped refusal needs a separate skip press", async () => {
  const { api, user, action } = setup();
  action.mockRejectedValueOnce(new Error("backup_has_skipped"));
  vi.spyOn(api, "backupCreate").mockResolvedValue({ ...job, phase: "done" });
  await screen.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await user.click(screen.getByText("Confirm"));
  const skip = await screen.findByRole("button", { name: "Bỏ qua sao lưu và dừng" });
  expect(action).toHaveBeenCalledTimes(1);
  await user.click(skip);
  expect(action).toHaveBeenLastCalledWith(null);
});
