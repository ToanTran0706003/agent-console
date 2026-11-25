import { fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { renderWithApi } from "../../test/render";
import { FakeApi } from "../../ipc/fake";
import { ExportDialog } from "./ExportDialog";

const props = { tabId: "export-tab", connectionId: "db-production", database: "banhang", sql: "SELECT 42" };
async function open(api = new FakeApi()) {
  const view = renderWithApi(<ExportDialog {...props} />, api);
  const button = await screen.findByRole("button", { name: "Xuất…" });
  await waitFor(() => expect(button).toBeEnabled());
  await view.user.click(button);
  return view;
}

// S-DB-12
test("export_note_says_rerun_read_only_without_limit", async () => {
  const { api } = await open();
  expect(screen.getByText("Xuất sẽ chạy lại câu lệnh này ở chế độ chỉ đọc, không giới hạn số dòng. Dữ liệu có thể khác với lưới nếu đã thay đổi.")).toBeVisible();
  expect(api.calls.some(call => call.name === "dbExport" || call.name === "pickSavePath")).toBe(false);
});

// S-DB-12
test("cancelled_picker_changes_nothing", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await waitFor(() => expect(api.calls.some(call => call.name === "pickSavePath")).toBe(true));
  expect(api.calls.some(call => call.name === "dbExport")).toBe(false);
  expect(screen.getByRole("dialog")).toBeVisible();
  expect(screen.queryByText(/Đã xuất/)).not.toBeInTheDocument();
});

// S-DB-12
test("export_sends_tab_sql_and_format", async () => {
  const api = new FakeApi(); api.nextPickedSavePath = "C:\\Exports\\rows.md";
  const { user } = await open(api);
  await user.selectOptions(screen.getByRole("combobox", { name: "Định dạng" }), "markdown");
  await user.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "dbExport", args: [props.tabId, props.connectionId, props.database, props.sql, "markdown", "C:\\Exports\\rows.md"] }));
  expect(await screen.findByRole("button", { name: "Mở thư mục" })).toBeEnabled();
  await user.click(screen.getByRole("button", { name: "Mở thư mục" }));
  expect(api.calls).toContainEqual({ name: "openFolder", args: ["C:\\Exports"] });
});

// S-DB-12
test("cancel_calls_db_cancel", async () => {
  const api = new FakeApi(); api.nextPickedSavePath = "C:\\rows.csv";
  let reject!: (error: unknown) => void;
  vi.spyOn(api, "dbExport").mockImplementation(() => new Promise((_resolve, fail) => { reject = fail; }));
  const cancel = vi.spyOn(api, "dbCancel").mockImplementation(async () => {
    reject({ kind: "cancelled", message: "cancelled", sqlstate: null, detail: null, hint: null, position: null, rejection: null });
    return null;
  });
  const { user } = await open(api);
  await user.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  expect(await screen.findByRole("status")).toHaveTextContent("Đang xuất… 00:00");
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  expect(screen.getByRole("dialog")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Huỷ" }));
  await waitFor(() => expect(cancel).toHaveBeenCalledWith(props.tabId));
  expect(await screen.findByText("Đã huỷ xuất. File đang ghi dở đã được xoá.")).toBeVisible();
});

// S-DB-12
test("write_statement_export_disabled_with_reason", async () => {
  const { user } = renderWithApi(<ExportDialog {...props} sql="DELETE FROM don_hang" />);
  await waitFor(() => expect(screen.getByRole("button", { name: "Xuất…" })).toBeDisabled());
  await user.hover(screen.getByRole("button", { name: "Xuất…" }).parentElement!);
  expect(await screen.findByText("Chỉ xuất được một câu lệnh đọc dữ liệu.")).toBeInTheDocument();
});

// S-DB-12
test("export_error_shows_translated_title_and_detail", async () => {
  const api = new FakeApi(); api.nextPickedSavePath = "C:\\rows.csv";
  vi.spyOn(api, "dbExport").mockRejectedValue({ kind: "server", message: "disk quota exceeded", sqlstate: "53100", detail: null, hint: null, position: null, rejection: null });
  const { user } = await open(api);
  await user.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await screen.findByText("disk quota exceeded");
  await user.click(screen.getByText("Chi tiết"));
  expect(screen.getByText("disk quota exceeded")).toBeVisible();
  expect(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" })).toBeEnabled();
  expect(screen.getByText("Máy chủ báo lỗi")).toBeInTheDocument();
});

// S-DB-12
test("folder_error_retry_does_not_rerun_sql", async () => {
  const api = new FakeApi(); api.nextPickedSavePath = "C:\\Exports\\rows.csv";
  const folder = vi.spyOn(api, "openFolder").mockRejectedValueOnce(new Error("folder unavailable")).mockResolvedValue(undefined);
  const exported = vi.spyOn(api, "dbExport");
  const { user } = await open(api);
  await user.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await user.click(await screen.findByRole("button", { name: "Mở thư mục" }));
  await screen.findByText("folder unavailable");
  await user.click(screen.getByRole("button", { name: "Thử lại" }));
  await waitFor(() => expect(folder).toHaveBeenCalledTimes(2));
  expect(exported).toHaveBeenCalledTimes(1);
});

// S-DB-12
test("cancel_error_retry_retries_cancel", async () => {
  const api = new FakeApi(); api.nextPickedSavePath = "C:\\rows.csv";
  let reject!: (error: unknown) => void;
  vi.spyOn(api, "dbExport").mockImplementation(() => new Promise((_resolve, fail) => { reject = fail; }));
  const cancel = vi.spyOn(api, "dbCancel").mockRejectedValueOnce(new Error("cancel transport unavailable"))
    .mockImplementation(async () => { reject({ kind: "cancelled", message: "cancelled", sqlstate: null, detail: null, hint: null, position: null, rejection: null }); return null; });
  const { user } = await open(api);
  await user.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await user.click(await screen.findByRole("button", { name: "Huỷ" }));
  await screen.findByText("cancel transport unavailable");
  await user.click(screen.getByRole("button", { name: "Thử lại" }));
  await waitFor(() => expect(cancel).toHaveBeenCalledTimes(2));
  expect(await screen.findByText("Đã huỷ xuất. File đang ghi dở đã được xoá.")).toBeVisible();
});
