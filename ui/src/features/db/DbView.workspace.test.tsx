import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { setLanguage } from "../../i18n";
import "./DbView";

configure({ asyncUtilTimeout: 10_000 });
beforeEach(() => {
  localStorage.clear();
  Object.defineProperties(Range.prototype, {
    getClientRects: { configurable: true, value: () => [] },
    getBoundingClientRect: { configurable: true, value: () => new DOMRect() },
  });
});
afterEach(() => { localStorage.clear(); vi.restoreAllMocks(); });
const key = "ac.db.workspace";
const runs = (api: FakeApi) => api.calls.filter(call => call.name === "dbRun");
function saved(connectionId = "db-production") {
  return { version: 1, currentConnectionId: connectionId, selectedDatabase: { [connectionId]: "banhang" },
    tabs: [{ kind: "query", id: "saved-query", connectionId, database: "banhang", number: 1, sql: "select 42",
      lastRun: { keyword: "SELECT", rows: 1, durationMs: 320, finishedAt: "2026-11-23T07:05:00Z", failed: false } }],
    activeTabId: "saved-query", panelWidth: 300, recent: {} };
}
async function open(api = new FakeApi()) {
  const view = renderWithApi(<App />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Cơ sở dữ liệu" }));
  await screen.findByRole("button", { name: "Truy vấn mới" });
  return { ...view, api };
}
function paste(editor: HTMLElement, sql: string) {
  editor.focus();
  fireEvent.paste(editor, { clipboardData: { getData: () => sql } });
}

// S-DB-10
test("keeps_tabs_sql_and_results_across_view_switch", async () => {
  const { api } = await open();
  fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
  const editor = await screen.findByRole("textbox", { name: "Trình soạn SQL" });
  paste(editor, "select 42");
  fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
  const cell = await screen.findByRole("gridcell", { name: "42" });
  act(() => useUi.getState().setView("chat"));
  expect(cell).toBeInTheDocument();
  expect(cell).not.toBeVisible();
  act(() => useUi.getState().setView("db"));
  expect(screen.getByRole("gridcell", { name: "42" })).toBe(cell);
  expect(runs(api)).toHaveLength(1);
});

// S-DB-10
test("restores_tabs_and_sql_after_restart_without_rows", async () => {
  localStorage.setItem(key, JSON.stringify(saved()));
  const { api } = await open();
  expect(await screen.findByRole("textbox", { name: "Trình soạn SQL" })).toHaveTextContent("select 42");
  expect(screen.getByText(/Lần chạy trước:/)).toHaveTextContent("320 ms");
  expect(screen.queryByRole("gridcell")).toBeNull();
  expect(runs(api)).toHaveLength(0);
  expect(document.querySelector(".db-query-status")).toHaveTextContent(/^PRODChỉ đọc$/);
  expect(screen.getByText("Kết quả cũ không được lưu. Bấm Chạy lại để xem.")).toBeVisible();
});

// S-DB-10
test("restored_tab_never_runs_by_itself", async () => {
  const data = saved();
  const object = { kind: "object", id: "restored-object", connectionId: "db-production",
    location: { database: "banhang", schema: "public", object: { kind: "table", name: "don_hang", signature: null } },
    mode: "data", preview: false };
  localStorage.setItem(key, JSON.stringify({ ...data, tabs: [...data.tabs, object], activeTabId: object.id }));
  const { api } = await open();
  expect(await screen.findByRole("tab", { name: "Cấu trúc" })).toHaveAttribute("aria-selected", "true");
  await screen.findByText("character varying(24)");
  expect(runs(api)).toHaveLength(0);
});

// S-DB-10
test("workspace_never_persists_rows_passwords_or_error_detail", async () => {
  const { api } = await open();
  fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
  const editor = await screen.findByRole("textbox", { name: "Trình soạn SQL" });
  paste(editor, "select 42");
  fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
  await screen.findByRole("gridcell", { name: "42" });
  vi.spyOn(api, "dbRun").mockRejectedValueOnce({ kind: "server", message: "ROW-SECRET", detail: "PASSWORD-SECRET", sqlstate: "42703", hint: null, position: null, rejection: null });
  fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
  await waitFor(() => expect(screen.getByRole("alert")).toBeVisible());
  expect(screen.queryByText(/Lần chạy trước/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Thao tác với Kho bán hàng (production)" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Sửa kết nối…" }));
  fireEvent.click(await screen.findByRole("button", { name: "Đổi" }));
  fireEvent.change(screen.getByLabelText("Mật khẩu"), { target: { value: "CONNECTION-PASSWORD-SECRET" } });
  fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
  fireEvent.click(await screen.findByRole("button", { name: "Đóng" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Sửa kết nối" })).toBeNull());
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 650)); });
  fireEvent(window, new Event("beforeunload"));
  const raw = localStorage.getItem(key);
  expect(raw).not.toBeNull();
  expect(raw).toContain("select 42");
  expect(raw).not.toMatch(/ROW-SECRET|PASSWORD-SECRET|"columns"|"results"|"password"/);
  expect(JSON.parse(raw!).tabs[0].lastRun).toMatchObject({ keyword: "SELECT", failed: true, sqlstate: "42703" });
});

// S-DB-10
test("deleted_connection_tabs_are_dropped_with_notice", async () => {
  localStorage.setItem(key, JSON.stringify(saved("deleted-connection")));
  await open();
  expect(await screen.findByText(/không còn tồn tại/)).toBeVisible();
  expect(screen.queryByRole("textbox", { name: "Trình soạn SQL" })).toBeNull();
});

// S-DB-10
test("hidden_db_view_owns_no_shortcuts", async () => {
  const { api } = await open();
  fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
  const editor = await screen.findByRole("textbox", { name: "Trình soạn SQL" });
  paste(editor, "select 42");
  act(() => useUi.getState().openSession("s-run"));
  expect(editor).toBeInTheDocument();
  const composer = await screen.findByRole("textbox", { name: /Nhắn cho Claude/ });
  fireEvent.keyDown(composer, { key: "Enter", ctrlKey: true });
  fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
  await act(async () => { await Promise.resolve(); });
  expect(runs(api)).toHaveLength(0);
  expect(editor.closest("[inert]")).not.toBeNull();
});

// S-DB-10
test("unlisted_database_keeps_restored_sql_without_running_it", async () => {
  const value = saved();
  value.tabs[0]!.database = "deleted_database";
  value.selectedDatabase["db-production"] = "deleted_database";
  localStorage.setItem(key, JSON.stringify(value));
  const api = new FakeApi();
  vi.spyOn(api, "dbDatabases").mockResolvedValue([]);
  await open(api);
  await act(async () => { await Promise.resolve(); });
  expect(screen.getByRole("textbox", { name: "Trình soạn SQL" })).toHaveTextContent("select 42");
  fireEvent(window, new Event("beforeunload"));
  expect(localStorage.getItem(key)).toContain("select 42");
  expect(runs(api)).toHaveLength(0);
});

// S-DB-10
test.each(["has_more", "truncated"] as const)("incomplete_%s_result_metadata_omits_unknown_row_count", async flag => {
  localStorage.setItem(key, JSON.stringify(saved()));
  const api = new FakeApi();
  const original = api.dbRun.bind(api);
  vi.spyOn(api, "dbRun").mockImplementation(async (...args) => {
    const run = await original(...args); run.results[0]![flag] = true; return run;
  });
  const first = await open(api);
  fireEvent.click(screen.getByRole("button", { name: "Chạy lại" }));
  await screen.findByRole("gridcell", { name: "42" });
  fireEvent(window, new Event("beforeunload"));
  expect(JSON.parse(localStorage.getItem(key)!).tabs[0].lastRun.rows).toBeNull();
  first.unmount();
  await open();
  expect(screen.getByText(/Lần chạy trước:/)).not.toHaveTextContent("dòng");
});

// S-DB-10
test("restored_banner_disappears_when_a_run_starts", async () => {
  localStorage.setItem(key, JSON.stringify(saved()));
  const api = new FakeApi();
  const original = api.dbRun.bind(api);
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const run = vi.spyOn(api, "dbRun").mockImplementation(async (...args) => { await pending; return original(...args); });
  await open(api);
  fireEvent.click(screen.getByRole("button", { name: "Chạy lại" }));
  await waitFor(() => expect(run).toHaveBeenCalled());
  expect(screen.queryByText(/Lần chạy trước/)).toBeNull();
  await act(async () => release());
  await screen.findByRole("gridcell", { name: "42" });
});

// S-DB-10
test("workspace_notices_are_dismissible_and_english_uses_singular_tab", async () => {
  localStorage.setItem(key, JSON.stringify(saved("deleted-connection")));
  localStorage.setItem(`${key}.trimmed`, "1");
  await open();
  act(() => setLanguage("en"));
  const dropped = screen.getByText(/Dropped 1 tab because/).closest('[role="status"]')! as HTMLElement;
  const trimmed = screen.getByText(/Some saved SQL/).closest('[role="status"]')! as HTMLElement;
  fireEvent.click(within(dropped).getByRole("button", { name: "Dismiss notice" }));
  fireEvent.click(within(trimmed).getByRole("button", { name: "Dismiss notice" }));
  expect(dropped).not.toBeInTheDocument();
  expect(trimmed).not.toBeInTheDocument();
});

// S-DB-10
test("restored_failed_run_without_sqlstate_has_no_dangling_separator", async () => {
  const value = saved(); value.tabs[0]!.lastRun.failed = true;
  localStorage.setItem(key, JSON.stringify(value));
  await open();
  expect(screen.getByText(/Lần chạy trước chưa thành công/).textContent).not.toMatch(/·\s*$/);
});

// S-DB-10
test("flushes_latest_sql_beforeunload_and_restores_after_actual_remount", async () => {
  const first = await open();
  fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
  const editor = await screen.findByRole("textbox", { name: "Trình soạn SQL" });
  paste(editor, "select 42");
  fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
  await screen.findByRole("gridcell", { name: "42" });
  paste(editor, "; -- latest draft");
  fireEvent(window, new Event("beforeunload"));
  expect(localStorage.getItem(key)).toContain("latest draft");
  first.unmount();
  const { api } = await open();
  expect(await screen.findByRole("textbox", { name: "Trình soạn SQL" })).toHaveTextContent("latest draft");
  expect(screen.getByText(/Lần chạy trước:/)).toBeVisible();
  expect(screen.queryByRole("gridcell")).toBeNull();
  expect(runs(api)).toHaveLength(0);
});
