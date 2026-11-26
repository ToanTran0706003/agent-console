import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { DbData } from "./DbData";

afterEach(() => vi.restoreAllMocks());
const select = 'SELECT * FROM "public"."don_hang"';
const runs = (api: FakeApi) => api.calls.filter(call => call.name === "dbRun");
async function ready(columnName = "ma_don") {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(760);
  const api = new FakeApi();
  const object = api.seed.dbCatalog.get("db-production")!.get("banhang")!.get("public")!.find(item => item.name === "don_hang")!;
  object.info!.columns.find(column => column.name === "ma")!.name = columnName;
  renderWithApi(<DbData tabId="quick-filter-test" connectionId="db-production" location={{ database: "banhang", schema: "public", object }} label="Dữ liệu" active />, api);
  await screen.findByRole("grid");
  const input = screen.queryByRole("textbox", { name: `Lọc cột ${columnName}` });
  expect(input).not.toBeNull();
  return { api, input: input!, where: screen.getByRole("textbox", { name: "Bộ lọc WHERE" }) };
}
async function apply(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } });
  fireEvent.keyDown(input, { key: "Enter" });
  await act(async () => {});
}

// S-DB-16: raw quote/LIKE metacharacters must never become SQL syntax.
test("quick_filter_quotes_literal", async () => {
  const { api, input } = await ready();
  fireEvent.change(input, { target: { value: "O'Brien" } });
  expect(runs(api)).toHaveLength(1);
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(select + ' WHERE "ma_don"::text ILIKE \'%O\'\'Brien%\' ESCAPE \'\\\''));
  await apply(screen.getByRole("textbox", { name: "Lọc cột ma_don" }), "50%_\\");
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(select + ' WHERE "ma_don"::text ILIKE \'%50\\%\\_\\\\%\' ESCAPE \'\\\''));
  const sql = String(runs(api).at(-1)!.args[3]);
  expect(sql.endsWith("ESCAPE '\\'")).toBe(true);
  expect(api.calls.filter(call => call.name === "dbSplit").at(-1)?.args).toEqual([sql]);
});

// S-DB-16
test("quick_filter_and_where_combined", async () => {
  const { api, where } = await ready();
  await apply(where, "true OR false -- comment");
  await apply(screen.getByRole("textbox", { name: "Lọc cột ma_don" }), "abc");
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(select + ' WHERE (true OR false -- comment\n) AND "ma_don"::text ILIKE \'%abc%\' ESCAPE \'\\\''));
});

// S-DB-16
test("quick_filter_esc_clears_column", async () => {
  const { api, input } = await ready();
  await apply(input, "abc");
  const next = screen.getByRole("textbox", { name: "Lọc cột ma_don" });
  fireEvent.keyDown(next, { key: "Escape" });
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(select));
  expect(screen.getByRole("textbox", { name: "Lọc cột ma_don" })).toHaveValue("");
});

// S-DB-16: input context menus must not become a grid selection/copy action.
test("quick_filter_keeps_native_context_menu", async () => {
  const { input } = await ready();
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
  input.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
  expect(screen.queryByRole("menu")).toBeNull();
});

// S-DB-16: remounting after a filter must reveal and refocus a virtualized column.
test("quick_filter_restores_focus_to_an_offscreen_column", async () => {
  const { input } = await ready();
  const grid = screen.getByRole("grid");
  grid.scrollLeft = 800; fireEvent.scroll(grid);
  const far = screen.getByRole("textbox", { name: "Lọc cột cap_nhat_luc" });
  act(() => far.focus());
  await apply(far, "2026");
  await waitFor(() => expect(screen.getByRole("textbox", { name: "Lọc cột cap_nhat_luc" })).toHaveFocus());
  expect(input).not.toBeInTheDocument();
});

// S-DB-16: hostile names and values stay inside identifiers/literals, never statements.
test("quick_filter_quotes_hostile_column_names_and_values", async () => {
  const { api, input } = await ready('a"; DROP TABLE t; --');
  await apply(input, "x'; DELETE FROM secret; --");
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(select + ' WHERE "a""; DROP TABLE t; --"::text ILIKE \'%x\'\'; DELETE FROM secret; --%\' ESCAPE \'\\\''));
  expect(runs(api)).toHaveLength(2);
  expect(runs(api).at(-1)!.args[4]).toBeNull();
});

// S-DB-16
test("quick_filter_rejects_a_script_in_free_where_before_db_run", async () => {
  const { api, input, where } = await ready();
  fireEvent.change(where, { target: { value: "true; DELETE FROM secret" } });
  await apply(input, "safe");
  expect(await screen.findByRole("alert")).toHaveTextContent("Bộ lọc phải là một điều kiện");
  expect(runs(api)).toHaveLength(1);
});

// S-DB-16
test("quick_filter_sort_uses_applied_values_and_inputs_keep_native_shortcuts", async () => {
  const { api, input } = await ready();
  await apply(input, "saved");
  const current = screen.getByRole("textbox", { name: "Lọc cột ma_don" });
  fireEvent.change(current, { target: { value: "draft" } });
  const event = new KeyboardEvent("keydown", { key: "a", ctrlKey: true, bubbles: true, cancelable: true });
  current.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
  fireEvent.keyDown(current, { key: "Enter", isComposing: true });
  expect(runs(api)).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Sắp xếp cột ma_don" }));
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(select + ' WHERE "ma_don"::text ILIKE \'%saved%\' ESCAPE \'\\\'\nORDER BY "ma_don" ASC'));
  expect(screen.getByRole("textbox", { name: "Lọc cột ma_don" })).toHaveValue("draft");
});

// S-DB-12
test("exports_applied_filter_and_sort_without_unapplied_draft", async () => {
  const api = new FakeApi();
  const location = { database: "banhang", schema: "public", object: { name: "don_hang", kind: "table" as const, signature: null, row_estimate: null } };
  renderWithApi(<DbData tabId="data-export" connectionId="db-production" location={location} label="don_hang" active />, api);
  await screen.findByRole("grid");
  const filter = screen.getByRole("textbox", { name: "Bộ lọc WHERE" });
  fireEvent.change(filter, { target: { value: "id > 10" } });
  fireEvent.keyDown(filter, { key: "Enter" });
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun").at(-1)?.args[3]).toContain("WHERE id > 10"));
  const sort = within(screen.getByRole("grid")).getByRole("button", { name: /id/ });
  await waitFor(() => expect(sort).toBeEnabled()); fireEvent.click(sort);
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun").at(-1)?.args[3]).toContain('ORDER BY "id" ASC'));
  fireEvent.change(filter, { target: { value: "id > 999" } });
  const button = await screen.findByRole("button", { name: "Xuất…" });
  await waitFor(() => expect(button).toBeEnabled()); fireEvent.click(button);
  api.nextPickedSavePath = "C:\\rows.csv";
  fireEvent.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await waitFor(() => expect(api.calls.find(call => call.name === "dbExport")?.args).toEqual([
    "data-export", "db-production", "banhang", 'SELECT * FROM "public"."don_hang" WHERE id > 10\nORDER BY "id" ASC', "csv", "C:\\rows.csv",
  ]));
});
