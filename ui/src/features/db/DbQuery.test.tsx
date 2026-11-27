import { completionStatus, currentCompletions, startCompletion } from "@codemirror/autocomplete";
import { EditorView } from "@codemirror/view";
import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import dbStyles from "./db.css?raw";
// App loads DbView (with DbQuery, SqlEditor and CodeMirror) on demand. Loaded here it is ready before the first test: otherwise that
// test's findBy waits for the module loader while its own polling takes the thread from it (a cold first test waited 1.4 s and failed).
import "./DbView";

// findBy and waitFor give up after 1 s by default, which fits work that is quick. A step here renders the whole <App /> in jsdom or
// mounts a CodeMirror editor, and with two vitest runs sharing the CPUs (the merge gate) one step took 0.7 s to 1.4 s. These calls poll the
// state the test needs, so a longer limit costs nothing once it arrives. It stays below the 15 s testTimeout.
configure({ asyncUtilTimeout: 10_000 });

beforeEach(() => {
  localStorage.removeItem("ac.db.workspace"); localStorage.removeItem("ac.db.workspace.trimmed");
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
    fireEvent.click(await screen.findByRole("button", { name: "Thử nghiệm cục bộ" }));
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

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

async function confirmWrite() {
  const dialog = within(await screen.findByRole("alertdialog", { name: "Xem lại truy vấn ghi" }));
  fireEvent.click(dialog.getByRole("button", { name: "Tiếp tục" }));
  fireEvent.click(screen.getByRole("button", { name: "Xác nhận chạy" }));
}

function unopenedTable(api: FakeApi) {
  const schemas = api.seed.dbCatalog.get("db-production")!.get("banhang")!;
  const original = schemas.get("public")!.find(object => object.name === "don_hang")!;
  schemas.set("kho", [{ ...original, name: "ton_kho", info: { ...original.info!, columns: [
    { name: "ma_hang", data_type: "bigint", nullable: false, default: null, comment: null },
    { name: "gia_ban", data_type: "numeric(12,2)", nullable: false, default: null, comment: null },
  ] } }]);
}

// S-DB-14
test("autocomplete_knows_tables_never_opened", async () => {
  const api = new FakeApi(); unopenedTable(api);
  const { editor } = await openQuery(api);
  const view = EditorView.findFromDOM(editor)!;
  act(() => { view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "select * from kho." }, selection: { anchor: 18 } }); startCompletion(view); });
  await waitFor(() => expect(currentCompletions(view.state).map(option => option.label)).toContain("ton_kho"));
  fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
  const second = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "Trình soạn SQL" }))!;
  act(() => { second.dispatch({ changes: { from: 0, to: second.state.doc.length, insert: "select public." }, selection: { anchor: 14 } }); startCompletion(second); });
  await waitFor(() => expect(currentCompletions(second.state).map(option => option.label)).toContain("tong_don_hang"));
  expect(api.calls.filter(call => call.name === "dbCatalog")).toHaveLength(1);
  expect(api.calls.filter(call => call.name === "dbObjects" || call.name === "dbRun")).toHaveLength(0);
});

// S-DB-14
test("alias_columns_complete", async () => {
  const api = new FakeApi(); unopenedTable(api);
  const { editor } = await openQuery(api);
  const view = EditorView.findFromDOM(editor)!;
  act(() => { view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "select o. from kho.ton_kho o" }, selection: { anchor: 9 } }); startCompletion(view); });
  await waitFor(() => expect(currentCompletions(view.state).find(option => option.label === "gia_ban")).toMatchObject({ detail: "numeric(12,2)" }));
  expect(api.calls.filter(call => call.name === "dbObjects" || call.name === "dbTableInfo" || call.name === "dbRun")).toHaveLength(0);
});

// S-DB-14
test("ddl_run_refreshes_catalog_once", async () => {
  const { api, editor } = await openQuery(new FakeApi(), true);
  enterSql(editor, "CREATE TABLE catalog_fresh(id int); ALTER TABLE catalog_fresh ADD COLUMN value text; COMMENT ON TABLE catalog_fresh IS 'metadata';");
  shortcut(editor, "Enter", true); await confirmWrite();
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(1));
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbCatalog")).toHaveLength(2));
  const view = EditorView.findFromDOM(editor)!;
  act(() => view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "select 1" } }));
  shortcut(editor, "Enter");
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(2));
  expect(api.calls.filter(call => call.name === "dbCatalog")).toHaveLength(2);
});

// S-DB-13
test("prod write needs the exact typed target database and sends prod_confirm", async () => {
  const api = new FakeApi(); api.seed.dbConnections[0]!.write_enabled = true;
  const { editor } = await openQuery(api);
  enterSql(editor, "UPDATE don_hang SET x = 1"); shortcut(editor, "Enter");
  await confirmWrite();
  const typed = await screen.findByLabelText("Gõ tên cơ sở dữ liệu để xác nhận: banhang");
  const write = screen.getByRole("button", { name: "Ghi vào prod" });
  expect(write).toBeDisabled();
  expect(api.calls.some(c => c.name === "dbRun")).toBe(false);
  for (const value of ["BANHANG", "banhang "]) {
    fireEvent.change(typed, { target: { value } }); expect(write).toBeDisabled();
  }
  fireEvent.change(typed, { target: { value: "banhang" } }); fireEvent.click(write);
  await screen.findByText("UPDATE: 1 dòng");
  expect(api.calls.find(c => c.name === "dbRun")?.args.slice(1)).toEqual(["db-production", "banhang", "UPDATE don_hang SET x = 1", null, "banhang"]);
});

// S-DB-13
test("a prod read needs no typed name and keeps the environment in its status", async () => {
  const { api, editor } = await openQuery(); enterSql(editor, "select 42"); shortcut(editor, "Enter");
  await screen.findByRole("gridcell", { name: "42" });
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(api.calls.find(c => c.name === "dbRun")?.args.at(-1)).toBeNull();
  expect(document.querySelector(".db-query-status .db-environment-prod")).toHaveTextContent("PROD");
});

// S-DB-13
test("ProdConfirm from the core reopens the typed-name dialog for the captured execution", async () => {
  const api = new FakeApi(); api.seed.dbConnections[0]!.write_enabled = true;
  api.seed.dbConnections[0]!.environment = "dev";
  vi.spyOn(api, "dbRun").mockRejectedValueOnce({ kind: "prod_confirm", message: "type target", sqlstate: null, detail: null, hint: null, position: null, rejection: null });
  const { editor } = await openQuery(api);
  enterSql(editor, "UPDATE don_hang SET x = 1"); shortcut(editor, "Enter"); await confirmWrite();
  const typed = await screen.findByLabelText("Gõ tên cơ sở dữ liệu để xác nhận: banhang");
  enterSql(editor, "; DELETE FROM don_hang");
  fireEvent.change(typed, { target: { value: "banhang" } });
  fireEvent.click(screen.getByRole("button", { name: "Ghi vào prod" }));
  await screen.findByText("UPDATE: 1 dòng");
  expect(api.dbRun).toHaveBeenLastCalledWith(expect.any(String), "db-production", "banhang", "UPDATE don_hang SET x = 1", null, "banhang");
});

// S-DB-12: an edited buffer must never replace the SQL that produced the shown result.
test("exports_selected_result_from_executed_sql_after_buffer_edit", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 1; select 42");
  shortcut(editor, "Enter", true);
  const picker = await screen.findByRole("combobox", { name: "Chọn kết quả theo câu lệnh" });
  fireEvent.change(picker, { target: { value: "0" } });
  enterSql(editor, "; select 99");
  const button = await screen.findByRole("button", { name: "Xuất…" });
  await waitFor(() => expect(button).toBeEnabled());
  // S-DB-12: result actions share the section row instead of taking height from the grid.
  expect(screen.getByRole("tab", { name: /^Kết quả/ }).parentElement!.parentElement).toContainElement(button);
  fireEvent.click(button);
  api.nextPickedSavePath = "C:\\rows.csv";
  fireEvent.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await waitFor(() => expect(api.calls.find(call => call.name === "dbExport")?.args.slice(1)).toEqual([
    "db-production", "banhang", "select 1", "csv", "C:\\rows.csv",
  ]));
});

// S-DB-5, S-DB-6
test("runs the statement at the cursor, runs all, and closes the renamed tab", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 1; select 42");
  shortcut(editor, "Enter");
  expect(await screen.findByRole("gridcell", { name: "42" })).toBeInTheDocument();
  const run = api.calls.find(call => call.name === "dbRun")!;
  expect(run.args.slice(1)).toEqual(["db-production", "banhang", "select 42", null, null]);
  shortcut(editor, "Enter", true);
  await waitFor(() => expect(api.calls).toContainEqual({
    name: "dbRun", args: [run.args[0], "db-production", "banhang", "select 1; select 42", null, null],
  }));
  const picker = await screen.findByRole("combobox", { name: "Chọn kết quả theo câu lệnh" });
  expect(picker.parentElement).toHaveClass("select-wrap");
  fireEvent.change(picker, { target: { value: "0" } });
  expect(await screen.findByRole("gridcell", { name: "1" })).toBeInTheDocument();
  fireEvent.keyDown(screen.getByRole("tab", { name: /Truy vấn 1/ }), { key: "F2" });
  const rename = screen.getByRole("textbox", { name: "Đổi tên truy vấn" });
  fireEvent.change(rename, { target: { value: "Kiểm tra" } });
  fireEvent.keyDown(rename, { key: "Enter" });
  fireEvent.click(screen.getByRole("button", { name: /Đóng.*Kiểm tra/ }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "dbCloseTab", args: [run.args[0]] }));
});

// S-DB-6
test("requires both write confirmations as soon as the connection is saved", async () => {
  const api = new FakeApi();
  api.seed.dbConnections[0]!.environment = "dev";
  const { editor } = await openQuery(api);
  const reload = vi.spyOn(api, "dbConnectionsList").mockReturnValueOnce(new Promise(() => {}));
  fireEvent.click(screen.getByRole("button", { name: "Thao tác với Kho bán hàng (production)" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Sửa kết nối…" }));
  const connection = within(screen.getByRole("dialog", { name: "Sửa kết nối" }));
  fireEvent.click(connection.getByRole("switch", { name: "Cho phép ghi" }));
  fireEvent.click(connection.getByRole("button", { name: "Bật ghi" }));
  fireEvent.click(connection.getByRole("button", { name: "Lưu" }));
  await waitFor(() => expect(reload).toHaveBeenCalledTimes(1));
  fireEvent.click(screen.getByRole("button", { name: "Đóng" }));
  enterSql(editor, "UPDATE don_hang SET x = 1");
  shortcut(editor, "Enter");
  const confirm = within(await screen.findByRole("alertdialog", { name: "Xem lại truy vấn ghi" }));
  expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(0);
  fireEvent.click(confirm.getByRole("button", { name: "Tiếp tục" }));
  expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(0);
  fireEvent.click(confirm.getByRole("button", { name: "Xác nhận chạy" }));
  expect(await screen.findByText("UPDATE: 1 dòng")).toBeInTheDocument();
});

// S-DB-6: whatever the UI's copy of the connection says, a write never runs unconfirmed on a connection saved as writable
test("asks the saved connection before running a write the UI believes is read-only", async () => {
  const { api, editor } = await openQuery();
  api.seed.dbConnections[0] = { ...api.seed.dbConnections[0]!, write_enabled: true }; // saved elsewhere; this view was not told
  enterSql(editor, "UPDATE don_hang SET x = 1");
  shortcut(editor, "Enter");
  expect(await screen.findByRole("alertdialog", { name: "Xem lại truy vấn ghi" })).toBeInTheDocument();
  expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(0);
});

// S-DB-6
test("lets IME run and explain shortcuts through without starting a query", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 42");
  const delivered: boolean[] = [];
  for (const [key, shiftKey] of [["Enter", false], ["Enter", true], ["e", true]] as const) {
    await act(async () => {
      delivered.push(fireEvent.keyDown(editor, { key, ctrlKey: true, shiftKey, keyCode: 229 }));
    });
  }
  expect(api.calls.filter(call => call.name === "dbSplit" || call.name === "dbRun")).toEqual([]);
  expect(delivered).toEqual([true, true, true]);
});

// S-DB-6
test("lets IME cancel shortcuts through without cancelling the query", async () => {
  const api = new FakeApi();
  const run = api.dbRun.bind(api);
  const pending = deferred<void>();
  const running = vi.spyOn(api, "dbRun").mockImplementationOnce(async (...args) => {
    await pending.promise;
    return run(...args);
  });
  const { editor } = await openQuery(api);
  enterSql(editor, "select 42");
  shortcut(editor, "Enter");
  await waitFor(() => expect(running).toHaveBeenCalled());
  const cancel = vi.spyOn(api, "dbCancel");
  const delivered = fireEvent.keyDown(editor, { key: ".", ctrlKey: true, keyCode: 229 });
  pending.resolve();
  await screen.findByRole("gridcell", { name: "42" });
  expect(cancel).not.toHaveBeenCalled();
  expect(delivered).toBe(true);
});

// S-DB-6: the run, explain and cancel shortcuts also end the completion being chosen from, and Ctrl+Enter never accepts it
test.each([
  ["Ctrl+Enter", "Enter", false, 1],
  ["Ctrl+Shift+Enter", "Enter", true, 1],
  ["Ctrl+Shift+E", "E", true, 1],
  ["Ctrl+.", ".", false, 0],
] as const)("closes the completion popup on %s without accepting it", async (_name, key, shiftKey, splits) => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 1 fr");
  const view = EditorView.findFromDOM(editor)!;
  fireEvent.keyDown(editor, { key: " ", code: "Space", keyCode: 32, ctrlKey: true });
  await waitFor(() => expect(completionStatus(view.state)).toBe("active"));
  expect(document.querySelector(".cm-tooltip-autocomplete")).toBeInTheDocument();
  shortcut(editor, key, shiftKey);
  expect(api.calls.filter(call => call.name === "dbSplit")).toHaveLength(splits);
  expect(completionStatus(view.state)).toBeNull();
  expect(document.querySelector(".cm-tooltip-autocomplete")).not.toBeInTheDocument();
  expect(view.state.doc.toString()).toBe("select 1 fr");
});

// S-DB-6: while a query runs, a global hotkey takes Ctrl+. before the editor's own key handlers; the popup still closes
test("closes the completion popup when Ctrl+. cancels a running query", async () => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select pg_sleep(60)");
  shortcut(editor, "Enter");
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(1));
  enterSql(editor, " fr");
  const view = EditorView.findFromDOM(editor)!;
  fireEvent.keyDown(editor, { key: " ", code: "Space", keyCode: 32, ctrlKey: true });
  await waitFor(() => expect(completionStatus(view.state)).toBe("active"));
  shortcut(editor, ".");
  expect(completionStatus(view.state)).toBeNull();
  expect(document.querySelector(".cm-tooltip-autocomplete")).not.toBeInTheDocument();
  expect(await screen.findByText("Đã huỷ")).toBeInTheDocument();
  expect(api.calls.some(call => call.name === "dbCancel")).toBe(true);
});

// S-DB-6
test("fetches the next page after cancelling a pending split", async () => {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
  const { api, editor } = await openQuery();
  enterSql(editor, "select * from generate_series(1, 1005)");
  shortcut(editor, "Enter");
  const grid = await screen.findByRole("grid");
  const statements = await api.dbSplit("select 1");
  const pending = deferred<typeof statements>();
  vi.spyOn(api, "dbSplit").mockReturnValueOnce(pending.promise);
  shortcut(editor, "Enter");
  fireEvent.scroll(grid, { target: { scrollTop: 28 * 998 } });
  expect(api.calls.filter(call => call.name === "dbFetch")).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: "Huỷ" }));
  pending.resolve(statements);
  await screen.findByText("Đã huỷ");
  await waitFor(() => expect(grid.getAttribute("aria-rowcount")).toBe("1006"));
  expect(api.calls.filter(call => call.name === "dbFetch")).toHaveLength(1);
});

// S-DB-6
test.each([true, false])("preserves the right focus when a query ends (cancel focused: %s)", async focused => {
  const api = new FakeApi();
  const run = api.dbRun.bind(api);
  const pending = deferred<void>();
  vi.spyOn(api, "dbRun").mockImplementationOnce(async (...args) => {
    await pending.promise;
    return run(...args);
  });
  const { editor } = await openQuery(api);
  enterSql(editor, "select 42");
  shortcut(editor, "Enter");
  const cancel = await screen.findByRole("button", { name: "Huỷ" });
  const filter = screen.getByRole("searchbox", { name: "Lọc bảng, view…" });
  act(() => (focused ? cancel : filter).focus());
  pending.resolve();
  await screen.findByRole("gridcell", { name: "42" });
  expect(document.activeElement === (focused ? editor : filter)).toBe(true);
});

// S-DB-6
test.each([
  ["Kết quả (0)", "Chạy truy vấn để xem kết quả"],
  ["EXPLAIN", "Chạy EXPLAIN để xem kế hoạch truy vấn"],
])("describes how to fill the empty %s tab", async (tab, hint) => {
  await openQuery();
  fireEvent.click(screen.getByRole("tab", { name: tab }));
  expect(screen.queryByText(hint)).toBeInTheDocument();
});

// S-DB-6: a count growing from 9 to 10 must not move the tabs after it (C1), so it sits in a fixed-width slot: 4ch of its own
// caption-size tabular font fits "(99)" and leaves "(0)" a smaller gap than the tab-size 5ch did. It is secondary text (muted).
test("keeps the result and notice counts in fixed-width slots", async () => {
  await openQuery();
  for (const name of ["Kết quả (0)", "Thông báo (0)"]) {
    expect(screen.getByRole("tab", { name }).querySelector(".db-query-count")).toHaveTextContent("(0)");
  }
  const rule = /\.db-query-count\s*\{([^}]*)\}/.exec(dbStyles)?.[1] ?? "";
  expect(rule).toMatch(/min-inline-size:\s*4ch\s*;/);
  expect(rule).toMatch(/font-variant-numeric:\s*tabular-nums\s*;/);
  expect(rule).toMatch(/(?:^|[\s;])color:\s*var\(--muted-foreground\)\s*;/);
  expect(rule).toMatch(/font-size:\s*11px\s*;/);
});

// S-DB-6
test("shows query status and history text through shared tooltips", async () => {
  const { editor } = await openQuery();
  function tooltip(trigger: HTMLElement) {
    expect(trigger.closest("[title]")).toBeNull();
    // The tooltip opens 500 ms after the pointer enters (100 ms after another one closed). That is a real timer, and a loaded machine
    // runs it late: findBy then spent most of its wait on the delay. The hover runs on a fake clock that the test moves, nothing else does.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      fireEvent.pointerEnter(trigger, { pointerType: "mouse" });
      act(() => { vi.advanceTimersByTime(500); });
    } finally {
      vi.useRealTimers();
    }
    expect(screen.getByRole("tooltip")).toHaveTextContent(trigger.textContent!);
    fireEvent.pointerLeave(trigger, { pointerType: "mouse" });
  }
  tooltip(screen.getByText("Kho bán hàng (production) · banhang"));
  expect(document.querySelector(".db-query-status")).toHaveTextContent(/^PRODChỉ đọc$/);
  enterSql(editor, "select 42");
  shortcut(editor, "Enter");
  await screen.findByRole("gridcell", { name: "42" });
  const status = within(document.querySelector<HTMLElement>(".db-query-status")!);
  tooltip(status.getByText("1 dòng"));
  tooltip(status.getByText(/\d+ ms/));
  const sql = "UPDATE don_hang SET x = 1";
  const view = EditorView.findFromDOM(editor)!;
  act(() => view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } }));
  enterSql(editor, sql);
  shortcut(editor, "Enter");
  await screen.findByRole("alert");
  fireEvent.click(screen.getByRole("tab", { name: "Lịch sử" }));
  const entry = await screen.findByRole("button", { name: /UPDATE don_hang/ });
  tooltip(within(entry).getByText(sql));
  const error = entry.querySelector<HTMLElement>(".db-query-warning")!;
  expect(error).toBeInTheDocument();
  expect(error).toHaveTextContent("Đã xảy ra lỗi");
  const detail = entry.parentElement!.querySelector("details")!;
  expect(detail).not.toHaveAttribute("open");
  expect(detail).toHaveTextContent("Chi tiết");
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
  expect(await screen.findByText("Đã huỷ")).toBeInTheDocument();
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
  expect(api.calls.filter(call => call.name === "dbSplit").map(call => call.args)).toEqual([["select 42"], ["select 42"]]);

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
test("shows the highest-own-cost plan node and restores history into the editor", async () => {
  const api = new FakeApi();
  const run = api.dbRun.bind(api);
  vi.spyOn(api, "dbRun").mockImplementation(async (...args) => ({
    ...await run(...args),
    plan: JSON.stringify([{ Plan: { "Node Type": "Limit", "Total Cost": 5, Plans: [{ "Node Type": "Seq Scan", "Total Cost": 18 }] } }]),
  }));
  const { editor } = await openQuery(api);
  enterSql(editor, "select 123");
  shortcut(editor, "E", true);
  expect(await screen.findByText("Tốn nhất (chi phí riêng)")).toBeInTheDocument();
  expect(screen.getByText("Tốn nhất (chi phí riêng)").closest('[role="treeitem"]')).toHaveTextContent("Seq Scan");
  fireEvent.click(screen.getByRole("tab", { name: "Lịch sử" }));
  const entry = await screen.findByRole("button", { name: /select 123/ });
  fireEvent.keyDown(editor, { key: "a", ctrlKey: true });
  enterSql(editor, "select 456");
  fireEvent.click(entry);
  expect(editor).toHaveTextContent("select 123");
  expect(api.calls).toContainEqual({ name: "dbHistory", args: ["db-production", 100, null] });
  expect(api.dbRun).toHaveBeenCalledTimes(1);
  expect(api.dbRun).toHaveBeenCalledWith(expect.any(String), "db-production", "banhang", "select 123", { analyze: false }, null);
});

// S-DB-11
test.each([false, true])("explain_menu_selects_only_the_plan_tab (analyze=%s)", async analyze => {
  const { api, editor } = await openQuery();
  enterSql(editor, "select 123");
  fireEvent.click(screen.getByRole("button", { name: "EXPLAIN" }));
  fireEvent.click(screen.getByRole("menuitem", { name: analyze ? /EXPLAIN ANALYZE/ : "EXPLAIN" }));
  await screen.findByRole("tree", { name: "Kế hoạch truy vấn" });
  expect(screen.getByRole("tab", { name: "EXPLAIN" })).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("tab", { name: /Kết quả/ })).toHaveAttribute("aria-selected", "false");
  expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(1);
});
