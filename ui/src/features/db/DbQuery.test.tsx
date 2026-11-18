import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";

beforeEach(() => {
  // jsdom has no Range layout. CodeMirror measures its rendered text on the next frame.
  Object.defineProperties(Range.prototype, {
    getClientRects: { configurable: true, value: () => [] },
    getBoundingClientRect: { configurable: true, value: () => new DOMRect() },
  });
});
afterEach(() => {
  Reflect.deleteProperty(Range.prototype, "getClientRects");
  Reflect.deleteProperty(Range.prototype, "getBoundingClientRect");
  vi.restoreAllMocks();
});

async function openQuery(api = new FakeApi(), writable = false) {
  renderWithApi(<App />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Cơ sở dữ liệu" }));
  if (writable) {
    fireEvent.click(await screen.findByRole("button", { name: "Kho bán hàng (production)" }));
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Thử nghiệm cục bộ" }));
  }
  fireEvent.click(await screen.findByRole("button", { name: "Truy vấn mới" }));
  return { api, editor: await screen.findByRole("textbox", { name: "Trình soạn SQL" }) };
}

function enterSql(editor: HTMLElement, sql: string) {
  const transfer = { getData: (format: string) => format === "text/plain" ? sql : "" };
  editor.focus();
  fireEvent.paste(editor, { clipboardData: transfer });
}

function shortcut(editor: HTMLElement, key: string, shiftKey = false) {
  fireEvent.keyDown(editor, { key, ctrlKey: true, shiftKey, keyCode: key === "E" ? 69 : undefined });
}

// S-DB-5, S-DB-6
test("runs the statement at the cursor, runs all, and closes the renamed tab", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 1; select 42");
  shortcut(editor, "Enter");
  expect(await screen.findByRole("gridcell", { name: "42" })).toBeInTheDocument();
  const run = api.calls.find(call => call.name === "dbRun")!;
  expect(run.args.slice(1)).toEqual(["db-production", "banhang", "select 42", null]);
  shortcut(editor, "Enter", true);
  await waitFor(() => expect(api.calls).toContainEqual({
    name: "dbRun", args: [run.args[0], "db-production", "banhang", "select 1; select 42", null],
  }));
  fireEvent.change(await screen.findByRole("combobox", { name: "Chọn kết quả theo câu lệnh" }), { target: { value: "0" } });
  expect(await screen.findByRole("gridcell", { name: "1" })).toBeInTheDocument();
  fireEvent.keyDown(screen.getByRole("tab", { name: /Truy vấn 1/ }), { key: "F2" });
  const rename = screen.getByRole("textbox", { name: "Đổi tên truy vấn" });
  fireEvent.change(rename, { target: { value: "Kiểm tra" } });
  fireEvent.keyDown(rename, { key: "Enter" });
  fireEvent.click(screen.getByRole("button", { name: /Đóng.*Kiểm tra/ }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "dbCloseTab", args: [run.args[0]] }));
});

// S-DB-5, S-DB-6
test("confirms a write script twice", async () => {
  const { api, editor } = await openQuery(new FakeApi(), true);
  enterSql(editor, "UPDATE don_hang SET x = 1; UPDATE don_hang SET x = 2");
  shortcut(editor, "Enter", true);
  const dialog = within(await screen.findByRole("alertdialog"));
  expect(dialog.getByText("UPDATE ×2")).toBeInTheDocument();
  expect(api.calls.some(call => call.name === "dbRun")).toBe(false);
  fireEvent.click(dialog.getByRole("button", { name: "Tiếp tục" }));
  expect(api.calls.some(call => call.name === "dbRun")).toBe(false);
  fireEvent.click(dialog.getByRole("button", { name: "Xác nhận chạy" }));
  expect(await screen.findByText("UPDATE: 1 dòng")).toBeInTheDocument();
});

// S-DB-6
test("fetches the next page when the user scrolls to the end of the result grid", async () => {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
  const { api, editor } = await openQuery();
  enterSql(editor, "select * from generate_series(1, 1005)");
  shortcut(editor, "Enter");
  const grid = await screen.findByRole("grid");
  expect(grid).toHaveAttribute("aria-rowcount", "1001");
  expect(api.calls.some(call => call.name === "dbFetch")).toBe(false);
  fireEvent.scroll(grid, { target: { scrollTop: 28 * 998 } });
  await waitFor(() => expect(grid).toHaveAttribute("aria-rowcount", "1006"));
  expect(api.calls.filter(call => call.name === "dbFetch")).toHaveLength(1);
  expect(within(grid).getByRole("gridcell", { name: "1005" })).toBeInTheDocument();
});

// S-DB-5, S-DB-6
test("keeps the selected database and splitter height attached to the query tab", async () => {
  const { api } = await openQuery();
  const splitter = screen.getByRole("separator", { name: "Chiều cao trình soạn SQL" });
  fireEvent.keyDown(splitter, { key: "ArrowDown" });
  expect(splitter).toHaveAttribute("aria-valuenow", "45");
  fireEvent.click(await screen.findByRole("treeitem", { name: "postgres" }));
  fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
  const second = screen.getByRole("separator", { name: "Chiều cao trình soạn SQL" });
  expect(second).toHaveAttribute("aria-valuenow", "40");
  const editor = screen.getByRole("textbox", { name: "Trình soạn SQL" });
  enterSql(editor, "select 20");
  shortcut(editor, "Enter");
  await screen.findByRole("gridcell", { name: "20" });
  expect(api.calls.find(call => call.name === "dbRun")?.args[2]).toBe("postgres");
  fireEvent.click(screen.getByRole("tab", { name: /Truy vấn 1/ }));
  expect(screen.getByRole("separator", { name: "Chiều cao trình soạn SQL" })).toHaveAttribute("aria-valuenow", "45");
});

// S-DB-6
test("offers to rerun an expired page using a fresh grid", async () => {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
  const { api, editor } = await openQuery();
  const sql = "select * from generate_series(1, 1200)";
  enterSql(editor, sql);
  shortcut(editor, "Enter");
  const grid = await screen.findByRole("grid");
  api.dbFailNext = { kind: "expired", message: "Expired", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
  fireEvent.scroll(grid, { target: { scrollTop: 28 * 998 } });
  expect(await screen.findByText("Kết quả đã hết hạn")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Chạy lại" }));
  await waitFor(() => expect(screen.getByRole("grid")).not.toBe(grid));
  expect(api.calls.filter(call => call.name === "dbRun").map(call => call.args[3])).toEqual([sql, sql]);
});

// S-DB-6
test("maps a rejection back to the editor and cancels a running query", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select '🚀'; UPDATE don_hang SET x = 1");
  shortcut(editor, "Enter");
  expect(await screen.findByRole("alert")).toHaveTextContent(/chỉ đọc/i);
  expect(editor.querySelector(".db-sql-error")).toHaveTextContent("UPDATE");
  fireEvent.keyDown(editor, { key: "a", ctrlKey: true });
  enterSql(editor, "select pg_sleep(60)");
  shortcut(editor, "Enter");
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(2));
  shortcut(editor, ".");
  expect(await screen.findByText("Đã hủy")).toBeInTheDocument();
  expect(api.calls.some(call => call.name === "dbCancel")).toBe(true);
});

// S-DB-6
test("runs an explicit selection and offers cached PostgreSQL identifiers", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 74; select 42");
  for (let i = 0; i < "select 42".length; i++) {
    fireEvent.keyDown(editor, { key: "ArrowLeft", shiftKey: true });
  }
  shortcut(editor, "Enter");
  expect(await screen.findByRole("gridcell", { name: "42" })).toBeInTheDocument();
  expect(api.calls.filter(call => call.name === "dbSplit").map(call => call.args)).toEqual([["select 42"]]);

  fireEvent.click(await screen.findByRole("treeitem", { name: "banhang" }));
  fireEvent.click(await screen.findByRole("treeitem", { name: "public" }));
  await screen.findByRole("treeitem", { name: /^Bảng/ });
  editor.focus();
  shortcut(editor, "a");
  enterSql(editor, "select * from public.don_");
  fireEvent.keyDown(editor, { key: " ", code: "Space", keyCode: 32, ctrlKey: true });
  expect(await screen.findByRole("option", { name: "don_hang" })).toBeInTheDocument();
});

// S-DB-6
test("shows the highest-cost plan node and restores history into the editor", async () => {
  const api = new FakeApi();
  const run = api.dbRun.bind(api);
  vi.spyOn(api, "dbRun").mockImplementation(async (...args) => ({
    ...await run(...args),
    plan: JSON.stringify([{ Plan: { "Node Type": "Limit", "Total Cost": 5, Plans: [{ "Node Type": "Seq Scan", "Total Cost": 18 }] } }]),
  }));
  const { editor } = await openQuery(api);
  enterSql(editor, "select 123");
  shortcut(editor, "E", true);
  expect(await screen.findByText("Chi phí cao nhất")).toBeInTheDocument();
  expect(screen.getByText("Chi phí cao nhất").closest("summary")).toHaveTextContent("Seq Scan");
  fireEvent.click(screen.getByRole("tab", { name: "Lịch sử" }));
  const entry = await screen.findByRole("button", { name: /select 123/ });
  fireEvent.keyDown(editor, { key: "a", ctrlKey: true });
  enterSql(editor, "select 456");
  fireEvent.click(entry);
  expect(editor).toHaveTextContent("select 123");
  expect(api.calls).toContainEqual({ name: "dbHistory", args: ["db-production", 100, null] });
  expect(api.dbRun).toHaveBeenCalledTimes(1);
  expect(api.dbRun).toHaveBeenCalledWith(expect.any(String), "db-production", "banhang", "select 123", { analyze: false });
});

