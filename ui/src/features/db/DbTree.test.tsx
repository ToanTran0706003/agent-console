import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { flushDbWorkspace, useDbWorkspace } from "../../state/dbWorkspace";
import DbView from "./DbView";
import { EditorView } from "@codemirror/view";
import { currentCompletions, startCompletion } from "@codemirror/autocomplete";
import { StrictMode } from "react";
import { DbSkeleton } from "./DbSkeleton";

beforeEach(() => localStorage.removeItem("ac.db.workspace"));
const row = (name: string | RegExp) => screen.getByRole("treeitem", { name });
const tabs = () => useDbWorkspace.getState().workspace.tabs;
const runs = (api: FakeApi) => api.calls.filter(call => call.name === "dbRun");
async function ready(count = 12, schema = "public", names?: string[]) {
  const api = new FakeApi();
  const schemas = api.seed.dbCatalog.get("db-production")!.get("banhang")!;
  const original = schemas.get("public")!.find(item => item.name === "don_hang")!;
  if (count === 10_000) { api.seed.dbCatalog.get("db-production")!.delete("postgres"); schemas.clear(); }
  schemas.set(schema, Array.from({ length: count }, (_, i) => ({ ...original, name: names?.[i] ?? `table_${i}` })));
  renderWithApi(<StrictMode><DbView /></StrictMode>, api);
  fireEvent.click(await screen.findByRole("treeitem", { name: "banhang" }));
  fireEvent.click(await screen.findByRole("treeitem", { name: schema }));
  fireEvent.click(await screen.findByRole("treeitem", { name: new RegExp(`Bảng.*${count.toLocaleString("vi-VN")}`) }));
  await waitFor(() => expect(document.querySelector('[role="treeitem"][aria-label="' + (names?.[0] ?? "table_0") + '"]')).not.toBeNull(), { timeout: 60_000 });
  return api;
}
function menu(name = "table_0") { fireEvent.contextMenu(row(name), { clientX: 180, clientY: 240 }); }

// S-DB-15: shrinking the viewport must keep its focused row visible.
test("resize_reveals_focused_virtual_row", async () => {
  const original = globalThis.ResizeObserver;
  let resize = () => {};
  vi.stubGlobal("ResizeObserver", class {
    constructor(private callback: () => void) {}
    observe(target: HTMLElement) { if (target.classList.contains("db-tree-viewport")) resize = this.callback; }
    unobserve() {} disconnect() {}
  });
  try {
    await ready(10_000);
    const viewport = document.querySelector<HTMLElement>(".db-tree-viewport")!;
    let height = 600;
    Object.defineProperty(viewport, "clientHeight", { configurable: true, get: () => height });
    act(resize); row("table_0").focus(); fireEvent.keyDown(row("table_0"), { key: "End" });
    await waitFor(() => expect(row("table_9999")).toHaveFocus());
    const previous = viewport.scrollTop;
    height = 140; act(resize);
    expect(viewport.scrollTop).toBe(previous + 460);
    expect(row("table_9999")).toHaveFocus();
  } finally { vi.stubGlobal("ResizeObserver", original); }
}, 90_000);

// S-DB-15: empty/loading feedback belongs above the virtual viewport.
test("empty_notice_precedes_tree", async () => {
  await ready(); fireEvent.change(screen.getByRole("searchbox"), { target: { value: "absent_table" } });
  const notice = await screen.findByText("Không tìm thấy đối tượng phù hợp.");
  expect(notice.compareDocumentPosition(screen.getByRole("tree")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});
test("tree_loading_does_not_grow_over_rows", () => {
  renderWithApi(<DbSkeleton region="tree" />, new FakeApi());
  expect(screen.getByRole("status").style.flexGrow).toBe("0");
});

// S-DB-15: the fake fixture must represent the explicit SELECT 100 action faithfully.
test("select_100_fake_fixture_respects_limit", async () => {
  const api = new FakeApi();
  const result = await api.dbRun("limit-fixture", "db-production", "banhang", 'SELECT * FROM "public"."don_hang" LIMIT 100;', null);
  expect(result.results[0]!.rows).toHaveLength(100);
  expect(result.results[0]!.has_more).toBe(false);
});

// S-DB-15
test("ten_thousand_tables_render_a_window", async () => {
  await ready(10_000);
  expect(document.querySelectorAll('[role="treeitem"]').length).toBeLessThan(60);
  expect(row("table_0")).toHaveAttribute("aria-setsize", "10000");
  expect(row("table_0")).toHaveAttribute("aria-posinset", "1");
  row("table_0").focus(); fireEvent.keyDown(row("table_0"), { key: "End" });
  await waitFor(() => expect(row("table_9999")).toHaveFocus());
  expect(document.querySelectorAll('[role="treeitem"]').length).toBeLessThan(60);
}, 90_000);

// S-DB-15: a filter must start at its first result even after scrolling to the end.
test("virtual_search_resets_scroll_and_preserves_filter_focus", async () => {
  await ready(10_000); row("table_0").focus(); fireEvent.keyDown(row("table_0"), { key: "End" });
  await waitFor(() => expect(row("table_9999")).toHaveFocus());
  const filter = screen.getByRole("searchbox"); filter.focus();
  fireEvent.change(filter, { target: { value: "table_1" } });
  await waitFor(() => expect(screen.queryByRole("treeitem", { name: "banhang" })).not.toBeNull());
  expect(row("table_1")).toBeInTheDocument(); expect(filter).toHaveFocus();
}, 90_000);

// S-DB-15
test("preview_tab_replaced_by_next_single_click", async () => {
  await ready(); fireEvent.click(row("table_0")); fireEvent.click(row("table_1"));
  expect(tabs()).toHaveLength(1);
  expect(tabs()[0]).toMatchObject({ preview: true, location: { object: { name: "table_1" } } });
  expect(screen.getByRole("tab", { name: /public.table_1/ })).toHaveClass("db-preview");
});
// S-DB-15
test("double_click_pins", async () => {
  await ready(); fireEvent.click(row("table_0")); expect(tabs()[0]).toMatchObject({ preview: true }); fireEvent.doubleClick(row("table_0")); fireEvent.click(row("table_1"));
  expect(tabs()).toHaveLength(2); expect(tabs()[0]).toMatchObject({ preview: false });
});
// S-DB-15
test("edit_or_run_pins_preview", async () => {
  const api = await ready(); fireEvent.click(row("table_0"));
  expect(tabs()[0]).toMatchObject({ preview: true });
  fireEvent.click(screen.getByRole("tab", { name: "Dữ liệu" }));
  await waitFor(() => expect(runs(api)).toHaveLength(1));
  expect(tabs()[0]).toMatchObject({ preview: false });
  fireEvent.click(row("table_1")); expect(tabs()).toHaveLength(2);
});
// S-DB-15
test("preview_tab_opens_structure_not_data_run", async () => {
  const api = await ready(); fireEvent.click(row("table_0"));
  expect(screen.getByRole("tab", { name: "Cấu trúc" })).toHaveAttribute("aria-selected", "true");
  await screen.findByText("character varying(24)"); expect(runs(api)).toHaveLength(0);
});
// S-DB-15
test("select_100_runs_only_on_click", async () => {
  const api = await ready(); menu(); expect(runs(api)).toHaveLength(0);
  expect(screen.queryByRole("menuitem", { name: "SELECT 100 dòng" })).not.toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "SELECT 100 dòng" }));
  await waitFor(() => expect(runs(api)).toHaveLength(1));
  expect(runs(api)[0]!.args[3]).toBe('SELECT * FROM "public"."table_0" LIMIT 100;');
  fireEvent.click(row("table_1")); expect(runs(api)).toHaveLength(1);
});
// S-DB-15
test("copy_name_quotes_when_needed", async () => {
  const write = vi.fn().mockResolvedValue(undefined);
  await ready(2, "public", ["table_0", 'Odd"Name']);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: write } }); menu();
  expect(screen.queryByRole("menuitem", { name: "Sao chép tên" })).not.toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Sao chép tên" }));
  await waitFor(() => expect(write).toHaveBeenLastCalledWith("public.table_0")); menu('Odd"Name');
  fireEvent.click(screen.getByRole("menuitem", { name: "Sao chép tên" }));
  await waitFor(() => expect(write).toHaveBeenLastCalledWith('public."Odd""Name"'));
});
// S-DB-15
test("new_query_here_sets_default_schema", async () => {
  const api = await ready(12, "warehouse"); menu();
  expect(screen.queryByRole("menuitem", { name: "Truy vấn mới tại đây" })).not.toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Truy vấn mới tại đây" }));
  expect(tabs().at(-1)).toMatchObject({ kind: "query", database: "banhang", defaultSchema: "warehouse", sql: "" });
  await waitFor(() => expect(api.calls.some(call => call.name === "dbCatalog")).toBe(true));
  const editor = EditorView.findFromDOM(screen.getByRole("textbox", { name: "Trình soạn SQL" }))!;
  await act(async () => { editor.dispatch({ changes: { from: 0, insert: "SELECT * FROM ta" }, selection: { anchor: 16 } }); startCompletion(editor); });
  await waitFor(() => expect(currentCompletions(editor.state).map(item => item.label)).toContain("table_0"));
  expect(runs(api)).toHaveLength(0);
});
// S-DB-15
test("recent_tables_kept_and_capped", async () => {
  await ready(); for (let i = 0; i < 12; i++) fireEvent.click(row(`table_${i}`));
  fireEvent.click(row("table_5"));
  const recent = screen.queryByRole("region", { name: "Gần đây" }); expect(recent).not.toBeNull();
  expect(within(recent!).getAllByRole("button")).toHaveLength(10);
  act(flushDbWorkspace);
  const saved = JSON.parse(localStorage.getItem("ac.db.workspace")!);
  expect(saved.recent["db-production"]).toHaveLength(10);
  expect(saved.recent["db-production"][0].object.name).toBe("table_5");
});
// S-DB-15
test("context_menu_by_keyboard", async () => {
  await ready(); row("table_0").focus(); fireEvent.keyDown(row("table_0"), { key: "F10", shiftKey: true });
  expect(screen.queryByRole("menuitem", { name: "SELECT 100 dòng" })).not.toBeNull();
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  expect(row("table_0")).toHaveFocus();
  fireEvent.keyDown(row("table_0"), { key: "ContextMenu" });
  expect(screen.getByRole("menuitem", { name: "Truy vấn mới tại đây" })).toBeInTheDocument();
});
