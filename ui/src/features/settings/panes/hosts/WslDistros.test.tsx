import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { en, vi as viText, setLanguage } from "../../../../i18n";
import { opsErrorKeys, opsErrorText } from "../../../ops/JobProgress";
import { FakeApi } from "../../../../ipc/fake";
import { defaultSeed } from "../../../../ipc/seed";
import { renderWithApi } from "../../../../test/render";
import { WslDistros } from "./WslDistros";
import type { OpJob } from "../../../../bindings/OpJob";

beforeEach(() => setLanguage("vi"));
function setup() {
  const seed = defaultSeed();
  seed.wslDistros = [{ name: "Ubuntu", state: "running", version: 2, isDefault: true, hostId: "wsl:Ubuntu", sessions: 1, working: 0 }];
  const session = seed.sessions[0]!;
  seed.sessions = [{ ...session, id: "cut-session", title: "Phiên cần giữ", host_id: "wsl:Ubuntu", state: "waiting_input" }];
  const api = new FakeApi(seed);
  return renderWithApi(<WslDistros />, api);
}
async function stopDialog() {
  await screen.findByText("Ubuntu");
  await act(async () => { screen.getByRole("button", { name: "Dừng" }).click(); });
  return within(await screen.findByRole("dialog"));
}
// S-OPS-3
it("stop needs two presses and sends the shown count", async () => {
  const { api, user } = setup();
  const stop = vi.spyOn(api, "wslStop").mockResolvedValue();
  const dialog = await stopDialog();
  expect(await dialog.findByText("Phiên cần giữ")).toBeVisible();
  await user.click(dialog.getByRole("button", { name: "Dừng" }));
  expect(stop).not.toHaveBeenCalled();
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(stop).toHaveBeenCalledWith("Ubuntu", 1, null));
});
// S-OPS-3
it("count_changed re-reads without retrying", async () => {
  const { api, user } = setup();
  const list = vi.spyOn(api, "wslDistros");
  const stop = vi.spyOn(api, "wslStop").mockRejectedValue(new Error("count_changed"));
  const dialog = await stopDialog();
  const before = list.mock.calls.length;
  await user.click(await dialog.findByRole("button", { name: "Dừng" }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  expect(await dialog.findByText(/Số phiên đã đổi/)).toBeVisible();
  expect(list.mock.calls.length).toBeGreaterThan(before);
  expect(stop).toHaveBeenCalledTimes(1);
  expect(dialog.getByRole("button", { name: "Dừng" })).toBeEnabled();
});
// S-OPS-3
it("a Busy refusal shows the blocking sessions", async () => {
  const { api, user } = setup();
  vi.spyOn(api, "wslStop").mockRejectedValue(new Error('ops_busy:{"working":["cut-session"],"opRunning":null,"held":false}'));
  const dialog = await stopDialog();
  await user.click(await dialog.findByRole("button", { name: "Dừng" }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  expect(await dialog.findByRole("alert")).toHaveTextContent("Phiên cần giữ");
});
// S-OPS-5
it("invalid and existing case-insensitive names are inline errors and keep submit disabled", async () => {
  const { user } = setup();
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhân bản…" }));
  const dialog = within(screen.getByRole("dialog"));
  const name = dialog.getByRole("textbox", { name: "Tên distro mới" });
  for (const value of ["-bad", "a..b", "a".repeat(65), "ubUNTu"]) {
    await user.clear(name);
    await user.type(name, value);
    expect(dialog.getByRole("alert")).toBeVisible();
    expect(dialog.getByRole("button", { name: "Nhân bản" })).toBeDisabled();
  }
  await user.clear(name);
  await user.type(name, "Ubuntu-copy");
  expect(dialog.getByRole("button", { name: "Nhân bản" })).toBeEnabled();
});
// S-OPS-4
it("export with a picked folder passes it", async () => {
  const { api, user } = setup();
  vi.spyOn(api, "pickFolder").mockResolvedValue("C:\\backups");
  const exp = vi.spyOn(api, "wslExport");
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Xuất…" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.click(dialog.getByRole("button", { name: "Chọn thư mục…" }));
  await user.click(dialog.getByRole("button", { name: "Xuất" }));
  await waitFor(() => expect(exp).toHaveBeenCalledWith("Ubuntu", "C:\\backups"));
});
// S-OPS-4
it("not_enough_space shows both numbers", async () => {
  const { api, user } = setup();
  vi.spyOn(api, "wslExport").mockRejectedValue(new Error("not_enough_space:12.5:3.0"));
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Xuất…" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Xuất" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("12.5 GB");
  expect(screen.getByRole("alert")).toHaveTextContent("3.0 GB");
});
// S-OPS-3
it("Escape closes the dialog and restores focus", async () => {
  const { user } = setup();
  await screen.findByText("Ubuntu");
  const trigger = screen.getByRole("button", { name: "Dừng" });
  await user.click(trigger);
  await screen.findByRole("dialog");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(trigger).toHaveFocus();
});

// S-OPS-3
it("count_changed shows the new list and sends its new count only after two more presses", async () => {
  const { api, user } = setup();
  const stop = vi.spyOn(api, "wslStop").mockRejectedValueOnce(new Error("count_changed")).mockResolvedValue();
  const dialog = await stopDialog();
  const oldSessions = await api.sessionsList();
  vi.spyOn(api, "sessionsList").mockResolvedValue([...oldSessions, { ...oldSessions[0]!, id: "new", title: "Phiên vừa mở" }]);
  const distros = await api.wslDistros();
  vi.spyOn(api, "wslDistros").mockResolvedValue([{ ...distros[0]!, sessions: 2 }]);
  await user.click(dialog.getByRole("button", { name: "Dừng" }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  expect(await dialog.findByText("Phiên vừa mở")).toBeVisible();
  expect(dialog.getByText(/2 phiên của app/)).toBeVisible();
  await user.click(dialog.getByRole("button", { name: "Dừng" }));
  expect(stop).toHaveBeenCalledTimes(1);
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(stop).toHaveBeenLastCalledWith("Ubuntu", 2, null));
});

// S-OPS-3
it("a failed stop-dialog read cannot confirm stale sessions", async () => {
  const { api, user } = setup();
  await screen.findByText("Ubuntu");
  vi.spyOn(api, "sessionsList").mockRejectedValue(new Error("read failed"));
  await user.click(screen.getByRole("button", { name: "Dừng" }));
  const dialog = within(screen.getByRole("dialog"));
  await dialog.findByRole("alert");
  expect(dialog.getByRole("button", { name: "Dừng" })).toBeDisabled();
});

// S-OPS-5
it("imports a picked tar to a new name with the default folder", async () => {
  const { api, user } = setup();
  const pick = vi.spyOn(api, "pickFiles").mockResolvedValue(["C:\\exports\\Ubuntu.tar"]);
  const imp = vi.spyOn(api, "wslImport");
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhập…" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.type(dialog.getByRole("textbox", { name: "Tên distro mới" }), "Ubuntu-new");
  expect(dialog.getByRole("button", { name: "Nhập" })).toBeDisabled();
  await user.click(dialog.getByRole("button", { name: "Chọn file .tar…" }));
  expect(pick).toHaveBeenCalledOnce();
  await user.click(dialog.getByRole("button", { name: "Nhập" }));
  await waitFor(() => expect(imp).toHaveBeenCalledWith("Ubuntu-new", "C:\\exports\\Ubuntu.tar", null));
});

// S-OPS-3
// S-OPS-4
// S-OPS-5
it("every error key used has vi and en text", () => {
  for (const key of opsErrorKeys) {
    for (const text of [en, viText]) {
      expect(text[`op15.error.${key}`], key).toBeTruthy();
      expect(text[`op15.error.${key}`]).not.toContain(`op15.error.${key}`);
    }
    for (const language of ["vi", "en"] as const) {
      setLanguage(language);
      const raw = key === "not_enough_space" ? `${key}:12:3` : key;
      expect(opsErrorText(raw)).not.toContain(key);
    }
  }
  expect(opsErrorText("private process output")).not.toContain("private process output");
  expect(Object.keys(en).filter(key => key.startsWith("op15."))).toEqual(Object.keys(viText).filter(key => key.startsWith("op15.")));
});

// S-OPS-3
it("the default fake can stop a distro with the sessions actually shown", async () => {
  const { user } = renderWithApi(<WslDistros />);
  await screen.findByText("ac-demo-running");
  await user.click(screen.getAllByRole("button", { name: "Dừng" }).find(button => !button.hasAttribute("disabled"))!);
  const dialog = within(screen.getByRole("dialog"));
  await waitFor(() => expect(dialog.getByRole("button", { name: "Dừng" })).toBeEnabled());
  await user.click(dialog.getByRole("button", { name: "Dừng" }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

// S-OPS-5
it("Enter in the name submits a valid clone", async () => {
  const { api, user } = setup();
  const clone = vi.spyOn(api, "wslClone");
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhân bản…" }));
  await user.type(screen.getByRole("textbox", { name: "Tên distro mới" }), "Ubuntu-copy{Enter}");
  await waitFor(() => expect(clone).toHaveBeenCalledWith("Ubuntu", "Ubuntu-copy"));
});

// S-OPS-3
it("a running clone with no source in IPC blocks distro actions with an explanation", async () => {
  const seed = defaultSeed();
  const job: OpJob = { id: "clone", kind: "distro_clone", distro: "new-target", hostId: null, phase: "running", bytesDone: null, elapsedS: 1, error: null, backupId: null };
  seed.opsJobs = [job];
  renderWithApi(<WslDistros />, new FakeApi(seed));
  await screen.findByText("ac-demo-running");
  await screen.findByText(/Nhân bản new-target/);
  expect(screen.getAllByRole("button", { name: "Xuất…" }).every(button => button.hasAttribute("disabled"))).toBe(true);
  expect(screen.getAllByText(/chưa rõ distro nguồn/).length).toBeGreaterThan(0);
});

// S-OPS-3
it("start is only available for a stopped distro and refreshes after starting", async () => {
  const { api, user } = renderWithApi(<WslDistros />);
  await screen.findByText("ac-demo-stopped");
  const start = vi.spyOn(api, "wslStart");
  const reads = vi.spyOn(api, "wslDistros");
  const buttons = screen.getAllByRole("button", { name: "Khởi động" });
  expect(buttons[0]).toBeDisabled();
  await user.click(buttons[1]!);
  await waitFor(() => expect(start).toHaveBeenCalledWith("ac-demo-stopped"));
  expect(reads).toHaveBeenCalled();
});

// S-OPS-3
it("has loading, empty and retryable error states", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "wslDistros").mockRejectedValueOnce(new Error("distro_list_failed")).mockResolvedValue([]);
  const { user } = renderWithApi(<WslDistros />, api);
  expect(screen.getAllByText("Đang đọc distro và phiên…").length).toBeGreaterThan(0);
  expect(await screen.findByRole("alert")).toHaveTextContent("Không đọc được danh sách WSL");
  await user.click(screen.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByText("Chưa có distro WSL nào")).toBeVisible();
});

// S-OPS-5
it("a non-tar picker result keeps import disabled", async () => {
  const { api, user } = setup();
  vi.spyOn(api, "pickFiles").mockResolvedValue(["C:\\wrong.zip"]);
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhập…" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.type(dialog.getByRole("textbox", { name: "Tên distro mới" }), "New-distro");
  await user.click(dialog.getByRole("button", { name: "Chọn file .tar…" }));
  expect(await dialog.findByRole("alert")).toHaveTextContent("Chọn đúng một file .tar");
  expect(dialog.getByRole("button", { name: "Nhập" })).toBeDisabled();
});

// S-OPS-4
it("a successful action still reports a failed refresh after the dialog closes", async () => {
  const { api, user } = setup();
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Xuất…" }));
  vi.spyOn(api, "wslDistros").mockRejectedValue(new Error("distro_list_failed"));
  vi.spyOn(api, "wslExport").mockResolvedValue({ id: "export", kind: "distro_export", distro: "Ubuntu", hostId: null, phase: "running", bytesDone: null, elapsedS: 0, error: null, backupId: null });
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Xuất" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(await screen.findByRole("alert")).toHaveTextContent("Không đọc được danh sách WSL");
});
