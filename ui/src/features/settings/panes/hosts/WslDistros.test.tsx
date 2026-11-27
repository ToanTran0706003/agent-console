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
  seed.dirtyBackupHosts = [];
  seed.wslDistros = [{ name: "Ubuntu", state: "running", version: 2, isDefault: true, hostId: "wsl:Ubuntu", sessions: 1, working: 0 }];
  const session = seed.sessions[0]!;
  seed.sessions = [{ ...session, id: "cut-session", title: "Phiên cần giữ", host_id: "wsl:Ubuntu", state: "waiting_input" }];
  const api = new FakeApi(seed);
  return renderWithApi(<WslDistros />, api);
}
async function stopDialog() {
  await screen.findByText("Ubuntu");
  await act(async () => { screen.getByRole("button", { name: /^Dừng/ }).click(); });
  return within(await screen.findByRole("alertdialog"));
}
// S-OPS-7
it.each(["vi", "en"] as const)("stop wording follows the backup plan in %s, including live confirmation", async language => {
  const { api, user } = setup();
  vi.spyOn(api, "backupNeed").mockResolvedValue("offered");
  const dialog = await stopDialog();
  await dialog.findByRole("checkbox", { name: "Sao lưu công việc trước" });
  await act(async () => setLanguage(language));
  const backs = language === "vi" ? "Sao lưu rồi dừng" : "Back up, then stop";
  const armed = language === "vi" ? "Bấm lần nữa để sao lưu và dừng" : "Press again to back up and stop";
  await user.click(dialog.getByRole("button", { name: backs }));
  expect(dialog.getByRole("button", { name: armed })).toBeEnabled();
  expect(dialog.getAllByRole("status").some(node => node.textContent === armed)).toBe(true);
  await user.click(dialog.getByRole("checkbox", { name: language === "vi" ? "Sao lưu công việc trước" : "Back up work first" }));
  const plainArmed = language === "vi" ? "Bấm lần nữa để dừng" : "Press again to stop";
  expect(dialog.getByRole("button", { name: plainArmed })).toBeEnabled();
  expect(dialog.getAllByRole("status").some(node => node.textContent === plainArmed)).toBe(true);
  await user.click(dialog.getByRole("checkbox", { name: language === "vi" ? "Xuất toàn bộ distro" : "Export the entire distro" }));
  expect(dialog.getByRole("button", { name: armed })).toBeEnabled();
});
// S-OPS-7
it("an unconfigured distro stops without querying a missing backup host", async () => {
  const seed = defaultSeed();
  seed.sessions = [];
  seed.hosts = seed.hosts.filter(host => host.kind === "local");
  seed.wslDistros = [{ name: "Ubuntu", state: "running", version: 2, isDefault: true, hostId: null, sessions: 0, working: 0 }];
  const api = new FakeApi(seed);
  const need = vi.spyOn(api, "backupNeed").mockRejectedValue(new Error("not_found"));
  const stop = vi.spyOn(api, "wslStop").mockResolvedValue();
  const { user } = renderWithApi(<WslDistros />, api);
  const dialog = await stopDialog();
  await user.click(dialog.getByRole("button", { name: /^Dừng/ }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(stop).toHaveBeenCalledWith("Ubuntu", 0, null));
  expect(need).not.toHaveBeenCalled();
});
// S-OPS-3
it("stop needs two presses and sends the shown count", async () => {
  const { api, user } = setup();
  const stop = vi.spyOn(api, "wslStop").mockResolvedValue();
  const dialog = await stopDialog();
  expect(await dialog.findByText("Phiên cần giữ")).toBeVisible();
  await user.click(dialog.getByRole("button", { name: /^Dừng/ }));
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
  await user.click(await dialog.findByRole("button", { name: /^Dừng/ }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  expect(await dialog.findByText(/Số phiên vừa thay đổi/)).toBeVisible();
  expect(list.mock.calls.length).toBeGreaterThan(before);
  expect(stop).toHaveBeenCalledTimes(1);
  expect(dialog.getByRole("button", { name: /^Dừng/ })).toBeEnabled();
});
// S-OPS-3
it("a Busy refusal shows the blocking sessions", async () => {
  const { api, user } = setup();
  vi.spyOn(api, "wslStop").mockRejectedValue(new Error('[host_busy] ops_busy:{"working":["cut-session"],"opRunning":null,"held":false}'));
  const dialog = await stopDialog();
  await user.click(await dialog.findByRole("button", { name: /^Dừng/ }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  expect(await dialog.findByRole("alert")).toHaveTextContent("Phiên cần giữ");
  await user.click(dialog.getByRole("button", { name: "Ẩn" }));
  expect(dialog.queryByRole("alert")).toBeNull();
  expect(dialog.getByRole("button", { name: /^Dừng/ })).toBeEnabled();
});
// S-OPS-5
it("invalid and existing case-insensitive names are inline errors and keep submit disabled", async () => {
  const { user } = setup();
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: /^Nhân bản.*…$/ }));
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
  await user.click(screen.getByRole("button", { name: /^Xuất.*…$/ }));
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
  await user.click(screen.getByRole("button", { name: /^Xuất.*…$/ }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Xuất" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("12.5 GB");
  expect(screen.getByRole("alert")).toHaveTextContent("3.0 GB");
});
// S-OPS-3
it("Escape closes the dialog and restores focus", async () => {
  const { user } = setup();
  await screen.findByText("Ubuntu");
  const trigger = screen.getByRole("button", { name: /^Dừng/ });
  await user.click(trigger);
  await screen.findByRole("alertdialog");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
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
  await user.click(dialog.getByRole("button", { name: /^Dừng/ }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  expect(await dialog.findByText("Phiên vừa mở")).toBeVisible();
  expect(dialog.getByText(/2 phiên của ứng dụng/)).toBeVisible();
  await user.click(dialog.getByRole("button", { name: /^Dừng/ }));
  expect(stop).toHaveBeenCalledTimes(1);
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(stop).toHaveBeenLastCalledWith("Ubuntu", 2, null));
});

// S-OPS-3
it("a failed stop-dialog read cannot confirm stale sessions", async () => {
  const { api, user } = setup();
  await screen.findByText("Ubuntu");
  vi.spyOn(api, "sessionsList").mockRejectedValue(new Error("read failed"));
  await user.click(screen.getByRole("button", { name: /^Dừng/ }));
  const dialog = within(screen.getByRole("alertdialog"));
  await dialog.findByRole("alert");
  expect(dialog.getByRole("button", { name: /^Dừng/ })).toBeDisabled();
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
  await user.click(dialog.getByRole("button", { name: "Chọn tệp .tar…" }));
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
  await screen.findByText("Ubuntu");
  await user.click(screen.getAllByRole("button", { name: /^Dừng/ }).find(button => !button.hasAttribute("disabled"))!);
  const dialog = within(screen.getByRole("alertdialog"));
  await waitFor(() => expect(dialog.getByRole("button", { name: "Sao lưu rồi dừng" })).toBeEnabled());
  await user.click(dialog.getByRole("button", { name: "Sao lưu rồi dừng" }));
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để sao lưu và dừng" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull(), { timeout: 2500 });
});

// S-OPS-5
it("Enter in the name submits a valid clone", async () => {
  const { api, user } = setup();
  const clone = vi.spyOn(api, "wslClone");
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: /^Nhân bản.*…$/ }));
  expect(screen.getByRole("textbox", { name: "Tên distro mới" })).toHaveValue("Ubuntu-copy");
  await user.type(screen.getByRole("textbox", { name: "Tên distro mới" }), "{Enter}");
  await waitFor(() => expect(clone).toHaveBeenCalledWith("Ubuntu", "Ubuntu-copy"));
});

// S-OPS-3
it("a running clone with no source in IPC blocks distro actions with an explanation", async () => {
  const seed = defaultSeed();
  const job: OpJob = { id: "clone", kind: "distro_clone", distro: "new-target", hostId: null, phase: "running", bytesDone: null, elapsedS: 1, error: null, backupId: null };
  seed.opsJobs = [job];
  renderWithApi(<WslDistros />, new FakeApi(seed));
  await screen.findByText("Ubuntu");
  await screen.findByText("Nhân bản thành new-target");
  expect(screen.getAllByRole("button", { name: /^Xuất.*…$/ }).every(button => button.hasAttribute("disabled"))).toBe(true);
  expect(screen.getAllByText(/Đang có một lần nhân bản/).length).toBeGreaterThan(0);
});

// S-OPS-3
it("Khởi động only on stopped distros", async () => {
  const { api, user } = renderWithApi(<WslDistros />);
  await screen.findByText("Debian");
  const start = vi.spyOn(api, "wslStart");
  const reads = vi.spyOn(api, "wslDistros");
  const buttons = screen.getAllByRole("button", { name: /^Khởi động/ });
  expect(buttons).toHaveLength(1);
  expect(buttons[0]).toHaveAccessibleName("Khởi động Debian");
  await user.click(buttons[0]!);
  await waitFor(() => expect(start).toHaveBeenCalledWith("Debian"));
  expect(reads).toHaveBeenCalled();
});

// S-OPS-3
it("has loading, empty and retryable error states", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "wslDistros").mockRejectedValueOnce(new Error("distro_list_failed")).mockResolvedValue([]);
  const { user } = renderWithApi(<WslDistros />, api);
  expect(screen.getAllByText("Đang đọc danh sách distro…").length).toBeGreaterThan(0);
  expect(await screen.findByRole("alert")).toHaveTextContent("Không đọc được danh sách WSL");
  await user.click(screen.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByText(/Chưa có distro WSL nào/)).toBeVisible();
});

// S-OPS-5
it("a non-tar picker result keeps import disabled", async () => {
  const { api, user } = setup();
  vi.spyOn(api, "pickFiles").mockResolvedValue(["C:\\wrong.zip"]);
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhập…" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.type(dialog.getByRole("textbox", { name: "Tên distro mới" }), "New-distro");
  await user.click(dialog.getByRole("button", { name: "Chọn tệp .tar…" }));
  expect(await dialog.findByRole("alert")).toHaveTextContent("Chọn đúng một tệp .tar");
  expect(dialog.getByRole("button", { name: "Nhập" })).toBeDisabled();
});

// S-OPS-4
it("a successful action still reports a failed refresh after the dialog closes", async () => {
  const { api, user } = setup();
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: /^Xuất.*…$/ }));
  vi.spyOn(api, "wslDistros").mockRejectedValue(new Error("distro_list_failed"));
  vi.spyOn(api, "wslExport").mockResolvedValue({ id: "export", kind: "distro_export", distro: "Ubuntu", hostId: null, phase: "running", bytesDone: null, elapsedS: 0, error: null, backupId: null });
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Xuất" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(await screen.findByRole("alert")).toHaveTextContent("Không đọc được danh sách WSL");
});

// S-OPS-3
it("stop success focuses its distro row after the stop trigger disappears", async () => {
  const { user } = setup();
  const dialog = await stopDialog();
  await dialog.findByText("Phiên cần giữ");
  await user.click(dialog.getByRole("button", { name: /^Dừng/ }));
  expect(dialog.getByRole("status")).toHaveTextContent("Bấm lần nữa để dừng");
  await user.click(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(screen.getByText("Ubuntu").closest("[tabindex]" )).toHaveFocus();
});

// S-OPS-5
it("empty import name has a neutral hint and a single tar hint", async () => {
  const { user } = setup();
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhập…" }));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.queryByRole("alert")).toBeNull();
  const input = dialog.getByRole("textbox");
  expect(input).toHaveAttribute("autocomplete", "off");
  expect(input).toHaveAttribute("spellcheck", "false");
  expect(input).toHaveAccessibleDescription(/Chữ không dấu/);
  expect(dialog.getAllByText("Chưa chọn tệp .tar.")).toHaveLength(1);
  expect(dialog.getByRole("button", { name: "Nhập" })).toBeDisabled();
});

// S-OPS-3
it("only known available states have actions and badges stay beside the name", async () => {
  const seed = defaultSeed();
  seed.wslDistros!.push({ ...seed.wslDistros![1]!, name: "Installing", state: "installing", version: null }, { ...seed.wslDistros![1]!, name: "Unknown", state: "unknown", version: null });
  renderWithApi(<WslDistros />, new FakeApi(seed));
  for (const name of ["Installing", "Unknown"]) {
    const row = (await screen.findByText(name)).closest(".settings-field")!;
    expect(within(row as HTMLElement).queryByRole("button")).toBeNull();
    expect(within(row as HTMLElement).getByRole("status")).toHaveTextContent("Distro đang cài hoặc chưa rõ trạng thái.");
    expect(row).not.toHaveTextContent("WSL");
  }
  const title = screen.getByText("Ubuntu").parentElement!;
  expect(within(title).getByText("Đang chạy")).toHaveClass("badge-success");
  expect(within(title).getByText("Máy của ứng dụng")).toBeVisible();
  expect(within(title).getByText("Mặc định")).toBeVisible();
});

// S-OPS-3
it("a working distro cannot stop and names its working sessions", async () => {
  const { api, user } = setup();
  await screen.findByText("Ubuntu");
  const sessions = await api.sessionsList();
  vi.spyOn(api, "sessionsList").mockResolvedValue([{ ...sessions[0]!, state: "needs_permission" }]);
  const distros = await api.wslDistros();
  vi.spyOn(api, "wslDistros").mockResolvedValue([{ ...distros[0]!, working: 1 }]);
  const stop = vi.spyOn(api, "wslStop");
  await user.click(screen.getByRole("button", { name: /^Dừng/ }));
  const dialog = within(screen.getByRole("alertdialog"));
  expect(await dialog.findByText(/Chưa dừng được vì Phiên cần giữ/)).toBeVisible();
  expect(dialog.getByRole("button", { name: /^Dừng/ })).toBeDisabled();
  expect(stop).not.toHaveBeenCalled();
});

// S-OPS-3
it("a mismatched shown session count re-reads without sending stop", async () => {
  const { api, user } = setup();
  await screen.findByText("Ubuntu");
  const distros = await api.wslDistros();
  const read = vi.spyOn(api, "wslDistros").mockResolvedValue([{ ...distros[0]!, sessions: 2 }]);
  const stop = vi.spyOn(api, "wslStop");
  const dialog = await stopDialog();
  await dialog.findByText("Phiên cần giữ");
  const before = read.mock.calls.length;
  await user.click(dialog.getByRole("button", { name: /^Dừng/ }));
  expect(read.mock.calls.length).toBeGreaterThan(before);
  expect(stop).not.toHaveBeenCalled();
});

// S-OPS-3
it("start errors can be dismissed without blocking import and refresh reads once", async () => {
  const { api, user } = renderWithApi(<WslDistros />);
  await screen.findByText("Debian");
  vi.spyOn(api, "wslStart").mockRejectedValue(new Error("distro_start_failed"));
  await user.click(screen.getByRole("button", { name: /^Khởi động Debian/ }));
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("Không khởi động được distro");
  expect(screen.getByRole("button", { name: "Nhập…" })).toBeEnabled();
  await user.click(within(alert).getByRole("button", { name: "Ẩn" }));
  expect(screen.queryByRole("alert")).toBeNull();
  const read = vi.spyOn(api, "wslDistros");
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
});

// S-OPS-3
it("stop confirmation expires after five seconds and never stops without a second press", async () => {
  vi.useFakeTimers();
  try {
    const { api } = setup();
    const stop = vi.spyOn(api, "wslStop");
    await act(async () => {});
    await act(async () => { screen.getByRole("button", { name: /^Dừng/ }).click(); });
    const dialog = within(screen.getByRole("alertdialog"));
    await act(async () => { dialog.getByRole("button", { name: /^Dừng/ }).click(); });
    expect(dialog.getByRole("button", { name: "Bấm lần nữa để dừng" })).toBeEnabled();
    await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    expect(dialog.getByRole("button", { name: /^Dừng/ })).toBeEnabled();
    expect(dialog.getByRole("status")).toBeEmptyDOMElement();
    expect(stop).not.toHaveBeenCalled();
  } finally { vi.useRealTimers(); }
});

// S-OPS-4
it("a running export hides distro actions behind one busy status and its end refreshes the list", async () => {
  vi.useFakeTimers();
  try {
    const api = new FakeApi();
    const job: OpJob = { id: "busy", kind: "distro_export", distro: "Ubuntu", hostId: "wsl:Ubuntu", phase: "running", elapsedS: 0, bytesDone: null, backupId: null, error: null };
    const jobs = vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
    const read = vi.spyOn(api, "wslDistros");
    renderWithApi(<WslDistros />, api);
    await act(async () => {});
    const row = within(screen.getByText("Ubuntu").closest(".settings-field") as HTMLElement);
    expect(row.queryByRole("button")).toBeNull();
    expect(row.getAllByRole("status")).toHaveLength(1);
    expect(row.getByRole("status")).toHaveTextContent("Distro này đang có tác vụ chạy.");
    const before = read.mock.calls.length;
    jobs.mockResolvedValue([{ ...job, phase: "done" }]);
    await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
    expect(read.mock.calls.length).toBeGreaterThan(before);
    expect(row.getByRole("button", { name: /^Dừng Ubuntu/ })).toBeEnabled();
  } finally { vi.useRealTimers(); }
});

// S-OPS-3
it("a session-free distro has no disconnect list", async () => {
  const seed = defaultSeed();
  seed.sessions = [];
  const { user } = renderWithApi(<WslDistros />, new FakeApi(seed));
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: /^Dừng Ubuntu/ }));
  const dialog = within(screen.getByRole("alertdialog"));
  expect(await dialog.findByText("Ứng dụng không có phiên nào trong distro này.")).toBeVisible();
  expect(dialog.queryByRole("list")).toBeNull();
});

// S-OPS-5
it("import success focuses the job status when its distro is not listed yet", async () => {
  const { api, user } = setup();
  const job: OpJob = { id: "import", kind: "distro_import", distro: "New", hostId: null, phase: "running", elapsedS: 0, bytesDone: null, backupId: null, error: null };
  vi.spyOn(api, "wslImport").mockResolvedValue(job);
  vi.spyOn(api, "opsJobs").mockResolvedValue([job]);
  vi.spyOn(api, "pickFiles").mockResolvedValue(["C:\\New.tar"]);
  await screen.findByText("Ubuntu");
  await user.click(screen.getByRole("button", { name: "Nhập…" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.type(dialog.getByRole("textbox"), "New");
  await user.click(dialog.getByRole("button", { name: "Chọn tệp .tar…" }));
  await user.click(dialog.getByRole("button", { name: "Nhập" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByRole("status")).toHaveFocus();
});
