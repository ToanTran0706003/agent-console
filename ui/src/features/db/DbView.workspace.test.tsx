import { act, configure, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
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
  fireEvent.click(screen.getByRole("button", { name: "Kho bán hàng (production)" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Sửa kết nối…" }));
  fireEvent.click(await screen.findByRole("button", { name: "Đổi" }));
  fireEvent.change(screen.getByLabelText("Mật khẩu"), { target: { value: "CONNECTION-PASSWORD-SECRET" } });
  fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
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
  act(() => useUi.getState().setView("chat"));
  expect(editor).toBeInTheDocument();
  expect(editor.closest("[inert]")).not.toBeNull();
  fireEvent.keyDown(window, { key: "Enter", ctrlKey: true });
  await act(async () => { await Promise.resolve(); });
  expect(runs(api)).toHaveLength(0);
});

// S-DB-10
test("deleted_database_tabs_are_dropped_without_running_sql", async () => {
  const value = saved();
  value.tabs[0]!.database = "deleted_database";
  value.selectedDatabase["db-production"] = "deleted_database";
  localStorage.setItem(key, JSON.stringify(value));
  const { api } = await open();
  expect(await screen.findByText(/không còn tồn tại/)).toBeVisible();
  expect(screen.queryByRole("textbox", { name: "Trình soạn SQL" })).toBeNull();
  expect(runs(api)).toHaveLength(0);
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
