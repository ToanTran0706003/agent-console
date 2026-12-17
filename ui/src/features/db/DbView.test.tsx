import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import appSource from "../../app/App.tsx?raw";
import App from "../../app/App";
import dbStyles from "./db.css?raw";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import type { ConnectionDialog } from "./ConnectionDialog";
import DbView from "./DbView";
import { DB_WORKSPACE_KEY, useDbWorkspace } from "../../state/dbWorkspace";
import { useUi } from "../../state/ui";
import { setLanguage, t } from "../../i18n";

const dialog = vi.hoisted(() => vi.fn<typeof ConnectionDialog>(() => null));
vi.mock("./ConnectionDialog", () => ({ ConnectionDialog: dialog }));
beforeEach(() => { localStorage.removeItem("ac.db.workspace"); localStorage.removeItem("ac.db.workspace.trimmed"); });
afterEach(() => vi.useRealTimers());

// findBy and waitFor give up after 1 s by default, which fits work that is quick. A step here renders the whole <App /> in jsdom and loads the tree
// from the FakeApi, and with two vitest runs sharing the CPUs (the merge gate) the first tree row took longer than 1 s to show. These calls poll the
// state the test needs, so a longer limit costs nothing once it arrives. It stays below the 15 s testTimeout.
configure({ asyncUtilTimeout: 10_000 });

async function ready(api = new FakeApi()) {
  const rendered = renderWithApi(<App />, api);
  await screen.findByText("Xem song song");
  return rendered;
}

async function openDb(api = new FakeApi()) {
  const rendered = await ready(api);
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  return rendered;
}

const row = (name: string | RegExp) => screen.getByRole("treeitem", { name });
const findRow = (name: string | RegExp) => screen.findByRole("treeitem", { name });
const expand = async (name: string | RegExp) => fireEvent.click(await findRow(name));

async function openSchema() {
  await expand("banhang");
  await expand("public");
}

async function openTable() {
  await openSchema();
  await expand(/Bảng.*4/);
  await expand("don_hang");
  fireEvent.click(screen.getByRole("tab", { name: "Cấu trúc" }));
  await screen.findByText("character varying(24)");
}

const runs = (api: FakeApi) => api.calls.filter(call => call.name === "dbRun");
const tableSql = 'SELECT * FROM "public"."don_hang"';

test("mounting and unmounting the Database view preserves an unreadable saved workspace", async () => {
  localStorage.setItem(DB_WORKSPACE_KEY, "{broken");
  for (let run = 0; run < 2; run++) {
    const { unmount } = await openDb();
    await screen.findByRole("button", { name: "Thử đọc lại" });
    const handle = await screen.findByRole("separator", { name: "Độ rộng cây cơ sở dữ liệu" });
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    unmount();
    expect(localStorage.getItem(DB_WORKSPACE_KEY)).toBe("{broken");
  }
});


// S-DB-10: first render and subsequent language changes never expose untranslated DB keys.
test("DbView renders both languages and switches vi to en without raw keys", async () => {
  const api = new FakeApi();
  renderWithApi(<DbView />, api);
  await screen.findByRole("button", { name: "Kho bán hàng (production)" });
  for (const language of ["vi", "en", "vi", "en"] as const) {
    act(() => setLanguage(language));
    expect(screen.getByRole("searchbox", { name: t("db.filter") })).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/\bdb\.(?:query|tree|connection|catalog|grid|ask|empty|choose|filter)[\w.]*/);
    for (const element of document.querySelectorAll("[aria-label], [title], [placeholder]")) {
      for (const attribute of ["aria-label", "title", "placeholder"]) expect(element.getAttribute(attribute) ?? "").not.toMatch(/^db\./);
    }
  }
  expect(runs(api)).toHaveLength(0);
});

function wholeCatalog(api: FakeApi) {
  const schemas = api.seed.dbCatalog.get("db-production")!.get("banhang")!;
  const object = schemas.get("public")!.find(object => object.name === "don_hang")!;
  schemas.set("kho", [{ ...object, name: "ton_kho", info: { ...object.info!, columns: [
    { name: "giá_bán", data_type: "numeric(12,2)", nullable: false, default: null, comment: null },
  ] } }]);
}

// S-DB-14
test("tree_search_over_whole_catalog", async () => {
  const api = new FakeApi(); wholeCatalog(api);
  renderWithApi(<DbView />, api);
  await expand("banhang");
  expect(await findRow("kho")).toHaveAttribute("aria-expanded", "false");
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "GIA_BAN" } });
  expect(await findRow(/giá_bán/)).toHaveAttribute("aria-level", "5");
  expect(row("kho")).toHaveAttribute("aria-expanded", "true");
  expect(row("ton_kho")).toHaveAttribute("aria-expanded", "true");
  expect(api.calls.filter(call => call.name === "dbObjects" || call.name === "dbRun")).toHaveLength(0);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "" } });
  expect(await findRow("kho")).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(screen.getByRole("button", { name: "Thử nghiệm cục bộ" }));
  await expand("banhang");
  fireEvent.click(screen.getByRole("button", { name: "Kho bán hàng (production)" }));
  await expand("banhang");
  expect(api.calls.filter(call => call.name === "dbCatalog" && call.args[0] === "db-production")).toHaveLength(1);
});

// S-DB-14
test("catalog_error_keeps_tree", async () => {
  const api = new FakeApi(); wholeCatalog(api);
  const read = vi.spyOn(api, "dbCatalog").mockRejectedValueOnce({ kind: "connect", message: "catalog unavailable", sqlstate: null, detail: null, hint: null, position: null, rejection: null });
  renderWithApi(<DbView />, api);
  await expand("banhang");
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByText("catalog unavailable")).toBeInTheDocument();
  await expand("public");
  expect(await findRow(/Bảng.*4/)).toBeInTheDocument();
  expect(api.calls.filter(call => call.name === "dbRun")).toHaveLength(0);
  fireEvent.click(alert.getByRole("button", { name: "Thử lại" }));
  await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "GIA_BAN" } });
  expect(await findRow(/giá_bán/)).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-DB-14
test("catalog_loading_truncation_and_explicit_refresh", async () => {
  const api = new FakeApi();
  const catalog = await api.dbCatalog("db-production", "banhang"); api.calls.length = 0;
  let resolve!: (value: typeof catalog) => void;
  const read = vi.spyOn(api, "dbCatalog").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  renderWithApi(<StrictMode><DbView /></StrictMode>, api);
  await expand("banhang");
  expect(await screen.findByRole("status", { name: "Đang tải cơ sở dữ liệu…" })).toBeInTheDocument();
  await act(async () => resolve({ ...catalog, truncated: true }));
  expect(await screen.findByText("Cấu trúc quá lớn, gợi ý chỉ gồm một phần")).toBeInTheDocument();
  expect(read).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "Làm mới cấu trúc" }));
  await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(screen.queryByText("Cấu trúc quá lớn, gợi ý chỉ gồm một phần")).toBeNull());
});

// S-DB-14: the cap must be visible without scrolling through hundreds of hits.
test("catalog_search_caps_rows_and_shows_remainder_before_tree", async () => {
  const api = new FakeApi();
  const schemas = api.seed.dbCatalog.get("db-production")!.get("banhang")!;
  const original = schemas.get("public")![0]!;
  schemas.set("many", Array.from({ length: 701 }, (_, i) => ({ ...original, name: "catalog_hit_" + i })));
  renderWithApi(<DbView />, api);
  fireEvent.change(await screen.findByRole("searchbox"), { target: { value: "catalog_hit" } });
  const notice = await screen.findByText("và 401 kết quả khác");
  expect(screen.getAllByRole("treeitem", { name: /^catalog_hit_/ }).length).toBeLessThan(40);
  expect(screen.getAllByRole("treeitem", { name: /^catalog_hit_/ })[0]).toHaveAttribute("aria-setsize", "300");
  expect(notice.compareDocumentPosition(screen.getByRole("tree")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "does_not_exist" } });
  expect(await screen.findByText("Không tìm thấy đối tượng phù hợp.")).toBeInTheDocument();
  expect(runs(api)).toHaveLength(0);
});

// S-DB-14
test("catalog_refresh_ignores_late_snapshot", async () => {
  const api = new FakeApi(); wholeCatalog(api);
  const old = await api.dbCatalog("db-production", "banhang");
  const fresh = structuredClone(old); fresh.schemas.find(schema => schema.name === "kho")!.relations[0]!.name = "fresh_table";
  let resolve!: (value: typeof old) => void;
  const read = vi.spyOn(api, "dbCatalog").mockImplementationOnce(() => new Promise(done => { resolve = done; })).mockResolvedValueOnce(fresh);
  renderWithApi(<DbView />, api);
  await expand("banhang");
  await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
  fireEvent.click(screen.getByRole("button", { name: "Làm mới cấu trúc" }));
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "fresh_table" } });
  expect(await findRow("fresh_table")).toBeInTheDocument();
  await act(async () => resolve(old));
  expect(row("fresh_table")).toBeInTheDocument();
  expect(read).toHaveBeenCalledTimes(2);
});

// S-DB-14: refreshing the header also invalidates in-flight lazy tree reads.
test("catalog_refresh_ignores_late_lazy_children", async () => {
  const api = new FakeApi();
  let resolve!: (value: { name: string; system: boolean }[]) => void;
  const schemas = vi.spyOn(api, "dbSchemas").mockImplementationOnce(() => new Promise(done => { resolve = done; }))
    .mockResolvedValueOnce([{ name: "fresh_schema", system: false }]);
  renderWithApi(<DbView />, api);
  await expand("banhang");
  await waitFor(() => expect(schemas).toHaveBeenCalledTimes(1));
  fireEvent.click(screen.getByRole("button", { name: "Làm mới cấu trúc" }));
  await waitFor(() => expect(row("banhang")).toHaveAttribute("aria-expanded", "false"));
  await expand("banhang");
  expect(await findRow("fresh_schema")).toBeInTheDocument();
  await act(async () => resolve([{ name: "stale_schema", system: false }]));
  expect(row("fresh_schema")).toBeInTheDocument();
  expect(screen.queryByRole("treeitem", { name: "stale_schema" })).toBeNull();
});

// S-DB-14: a partial catalog must not classify a same-named relation as a routine overload.
test("catalog_search_keeps_loaded_routine_kinds", async () => {
  const api = new FakeApi();
  const objects = api.seed.dbCatalog.get("db-production")!.get("banhang")!.get("public")!;
  objects.push({ ...objects.find(object => object.kind === "table")!, name: "tong_don_hang" });
  const catalog = await api.dbCatalog("db-production", "banhang");
  catalog.schemas.find(schema => schema.name === "public")!.relations = [];
  vi.spyOn(api, "dbCatalog").mockResolvedValue({ ...catalog, truncated: true });
  renderWithApi(<DbView />, api);
  await openSchema();
  await findRow(/Bảng.*5/);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "tong_don_hang" } });
  expect(await findRow("tong_don_hang(ma_khach bigint)")).toBeInTheDocument();
  expect(row("tong_don_hang(ma_don text)")).toBeInTheDocument();
  expect(screen.queryByRole("treeitem", { name: "tong_don_hang" })).toBeNull();
  expect(runs(api)).toHaveLength(0);
});

// S-DB-2, S-DB-6
test("opens Structure preview, explicitly loads data, keeps it on sub-tab changes, and closes its cursor", async () => {
  const { api } = renderWithApi(<DbView />);
  await openSchema();
  await expand(/Bảng.*4/);
  expect(runs(api)).toHaveLength(0);
  await expand("don_hang");
  fireEvent.click(screen.getByRole("tab", { name: "Dữ liệu" }));
  expect(screen.getByRole("tab", { name: "Dữ liệu" })).toHaveAttribute("aria-selected", "true");
  expect(await screen.findAllByRole("gridcell", { name: "don_hang-1" })).not.toHaveLength(0);
  const grid = screen.getByRole("grid");
  const id = 'data:["db-production","banhang","public","table","don_hang",null]';
  expect(runs(api).map(call => call.args)).toEqual([[id, "db-production", "banhang", tableSql, null, null]]);
  fireEvent.click(screen.getByRole("tab", { name: "Cấu trúc" }));
  expect(await screen.findByText("character varying(24)")).toBeVisible();
  fireEvent.click(screen.getByRole("tab", { name: "Dữ liệu" }));
  expect(screen.getByRole("grid")).toBe(grid);
  expect(runs(api)).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Đóng public.don_hang" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "dbCloseTab", args: [id] }));
});

// S-DB-6
test("appends data pages and reruns an expired cursor in a fresh grid", async () => {
  const height = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
  try {
    const { api } = renderWithApi(<DbView />);
    await openSchema();
    await expand(/Bảng.*4/);
    await expand("don_hang");
    fireEvent.click(screen.getByRole("tab", { name: "Dữ liệu" }));
    const grid = await screen.findByRole("grid");
    expect(grid).toHaveAttribute("aria-rowcount", "1001");
    fireEvent.scroll(grid, { target: { scrollTop: 28 * 998 } });
    await waitFor(() => expect(grid).toHaveAttribute("aria-rowcount", "2001"));
    expect(within(grid).getAllByRole("gridcell", { name: "don_hang-1005" }).length).toBeGreaterThan(0);
    expect(api.calls.filter(call => call.name === "dbFetch")).toEqual([{ name: "dbFetch", args: [runs(api)[0]!.args[0]] }]);
    api.dbFailNext = { kind: "expired", message: "Expired", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
    fireEvent.scroll(grid, { target: { scrollTop: 28 * 1998 } });
    expect(await screen.findByText("Kết quả đã hết hạn")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Chạy lại" }));
    await waitFor(() => expect(screen.getByRole("grid")).not.toBe(grid));
    expect(runs(api).map(call => call.args[3])).toEqual([tableSql, tableSql]);
  } finally {
    height.mockRestore();
    width.mockRestore();
  }
});

// S-DB-2, S-DB-6
test("quotes identifiers, cycles sort, and applies or clears one WHERE condition", async () => {
  const api = new FakeApi();
  const objects = api.seed.dbCatalog.get("db-production")!.get("banhang")!.get("public")!;
  const table = objects.find(object => object.name === "don_hang")!;
  table.name = 'don"hang';
  table.info!.columns[0]!.name = 'ma"don';
  renderWithApi(<DbView />, api);
  await openSchema();
  await expand(/Bảng.*4/);
  await expand('don"hang');
  fireEvent.click(screen.getByRole("tab", { name: "Dữ liệu" }));
  const sql = 'SELECT * FROM "public"."don""hang"';
  const order = '\nORDER BY "ma""don"';
  const grid = await screen.findByRole("grid");
  expect(runs(api)[0]!.args[3]).toBe(sql);
  for (const [index, suffix] of [`${order} ASC`, `${order} DESC`, ""].entries()) {
    const previous = screen.getByRole("grid");
    fireEvent.click(within(previous).getByRole("button", { name: /ma"don/ }));
    await waitFor(() => expect(screen.getByRole("grid")).not.toBe(previous));
    expect(runs(api)[index + 1]!.args[3]).toBe(sql + suffix);
  }
  const filter = screen.getByRole("textbox", { name: "Bộ lọc WHERE" });
  act(() => filter.focus());
  fireEvent.change(filter, { target: { value: ' "ma""don" = 1 ' } });
  expect(runs(api)).toHaveLength(4);
  fireEvent.keyDown(filter, { key: "Enter" });
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(sql + ' WHERE "ma""don" = 1'));
  await screen.findByRole("grid");
  fireEvent.change(filter, { target: { value: "1=1; DELETE FROM t" } });
  fireEvent.keyDown(filter, { key: "Enter" });
  expect(await screen.findByRole("alert")).toHaveTextContent("Bộ lọc phải là một điều kiện, không phải câu lệnh");
  expect(runs(api)).toHaveLength(5);
  fireEvent.keyDown(filter, { key: "Escape" });
  expect(filter).toHaveValue("");
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(sql));
  expect(await screen.findByRole("grid")).not.toBe(grid);

  // A line comment ending the filter must not swallow the ORDER BY a header click adds.
  fireEvent.change(filter, { target: { value: "true -- new orders" } });
  fireEvent.keyDown(filter, { key: "Enter" });
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(sql + " WHERE true -- new orders"));
  const filtered = await screen.findByRole("grid");
  fireEvent.click(within(filtered).getByRole("button", { name: /ma"don/ }));
  await waitFor(() => expect(runs(api).at(-1)?.args[3]).toBe(`${sql} WHERE true -- new orders${order} ASC`));

  // Enter with a modifier, or a key the app already handled, does not apply the filter.
  const count = runs(api).length;
  fireEvent.keyDown(filter, { key: "Enter", ctrlKey: true });
  const handled = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
  handled.preventDefault();
  filter.dispatchEvent(handled);
  await act(async () => {});
  expect(runs(api)).toHaveLength(count);
});

function connectionAction(name: string) {
  fireEvent.click(screen.getByRole("button", { name: "Thao tác với Kho bán hàng (production)" }));
  fireEvent.click(screen.getByRole("menuitem", { name }));
}

// S-DB-2, S-DB-5
test("pauses tab requests during disconnect and loads missing DDL after reconnect", async () => {
  const { api } = await openDb();
  const ddl = vi.spyOn(api, "dbObjectDdl");
  let finishDisconnect!: () => void;
  const pending = new Promise<null>(resolve => { finishDisconnect = () => resolve(null); });
  vi.spyOn(api, "dbDisconnect").mockReturnValueOnce(pending);
  await openTable();
  const structure = vi.spyOn(api, "dbTableInfo");
  connectionAction("Ngắt kết nối");
  expect(screen.getByText("character varying(24)")).toBeVisible();
  fireEvent.click(screen.getByRole("tab", { name: "DDL" }));
  await act(async () => {});
  expect(ddl).not.toHaveBeenCalled();

  await act(async () => finishDisconnect());
  const panel = within(screen.getByRole("tabpanel", { name: /public.don_hang/ }));
  expect(panel.getByText("Đã ngắt kết nối.")).toBeVisible();
  expect(ddl).not.toHaveBeenCalled();
  fireEvent.click(panel.getByRole("button", { name: "Kết nối lại" }));
  expect(await panel.findByText(/CREATE TABLE/)).toBeVisible();
  expect(ddl).toHaveBeenCalledTimes(1);
  expect(structure).not.toHaveBeenCalled();
});

// S-DB-2, S-DB-5
test.each([
  ["database", "other_catalog", false],
  ["host", "other-host", false],
  ["port", 5433, false],
  ["username", "other_user", false],
  ["name", "Kho bán hàng đổi tên", true],
] as const)("saving a changed %s preserves the table tab only for display edits", async (field, value, keepTab) => {
  const { api } = await openDb();
  await openTable();
  connectionAction("Sửa kết nối…");
  const props = dialog.mock.lastCall![0];
  const saved = { ...props.connection!, [field]: value };
  const info = vi.spyOn(api, "dbTableInfo");
  await act(async () => {
    api.seed.dbConnections[0] = saved;
    props.onSaved(saved);
  });
  await screen.findByRole("button", { name: saved.name });
  const tab = screen.queryByRole("tab", { name: /public.don_hang/ });
  if (keepTab) expect(tab).toBeVisible();
  else {
    expect(tab === null).toBe(true);
    expect(info).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Truy vấn mới" }));
    expect(useDbWorkspace.getState().workspace.tabs[0]).toHaveProperty("database", saved.database);
  }
});

// S-DB-5
test("keyboard tab close focuses the active tab and then the first tree row", async () => {
  const { user } = await openDb();
  await openTable();
  fireEvent.doubleClick(screen.getByRole("tab", { name: /^public.don_hang/ }));
  await expand("chi_tiet_don_hang");
  const firstTab = screen.getByRole("tab", { name: /^public.don_hang/ });
  screen.getByRole("button", { name: "Đóng public.chi_tiet_don_hang" }).focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement === firstTab).toBe(true);
  screen.getByRole("button", { name: "Đóng public.don_hang" }).focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement === row("banhang")).toBe(true);
});

// S-DB-5
test("closing the last tab focuses the filter when there are no tree rows", async () => {
  const { user } = await openDb();
  await openTable();
  const filter = screen.getByRole("searchbox", { name: "Lọc bảng, view…" });
  fireEvent.change(filter, { target: { value: "no matching table" } });
  screen.getByRole("button", { name: "Đóng public.don_hang" }).focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement === filter).toBe(true);
});

// S-DB-2, S-DB-5
test("keyboard schema retry returns focus to the schema and keeps arrow navigation", async () => {
  const { api, user } = await openDb();
  await expand("banhang");
  api.dbFailNext = { kind: "database", message: "catalog unavailable", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
  await expand("public");
  const failure = await screen.findByRole("alert");
  within(failure).getByRole("button", { name: "Thử lại" }).focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement === row("public")).toBe(true);
  const tables = await findRow(/Bảng.*4/);
  await user.keyboard("{ArrowRight}");
  expect(document.activeElement === tables).toBe(true);
  await user.keyboard("{ArrowDown}");
  expect(document.activeElement === row(/View/)).toBe(true);
});

// S-DB-5, S-GL-10
test("ignores width changes from IME arrow keys", async () => {
  await openDb();
  const handle = await screen.findByRole("separator");
  const width = handle.getAttribute("aria-valuenow");
  fireEvent.keyDown(handle, { key: "ArrowRight", isComposing: true });
  expect(handle).toHaveAttribute("aria-valuenow", width);
  fireEvent.keyDown(handle, { key: "ArrowLeft", keyCode: 229 });
  expect(handle).toHaveAttribute("aria-valuenow", width);
});

// S-DB-5, S-GL-11
test("sizes tabs to content within the spacing scale and keeps the full title in a tooltip", async () => {
  await openDb();
  await openTable();
  await expand("chi_tiet_don_hang");
  expect(/\.db-tab\s*\{[^}]*flex:\s*0 1 auto;[^}]*min-width:\s*160px;[^}]*max-width:\s*320px;/.test(dbStyles)).toBe(true);
  expect(/\.db-tab \.db-mode\s*\{[^}]*\bwidth:/.test(dbStyles)).toBe(false);
  expect(/\.db-ellipsis\s*\{[^}]*min-width:\s*0;[^}]*overflow-x:\s*clip;[^}]*text-overflow:\s*ellipsis;/.test(dbStyles)).toBe(true);
  expect(/\.db-tabs\s*\{[^}]*overflow-x:\s*auto;/.test(dbStyles)).toBe(true);
  act(() => screen.getByRole("tab", { name: /^public.chi_tiet_don_hang/ }).focus());
  expect(screen.getByRole("tooltip", { name: "public.chi_tiet_don_hang" })).toBeVisible();
});

// S-DB-5
test("opens from the sidebar, Ctrl K and Ctrl Shift D and loads the view lazily", async () => {
  const { api, user } = await ready();
  expect(api.calls.some(call => call.name === "dbConnectionsList")).toBe(false);
  expect(appSource).toMatch(/lazy\(\(\) => import\("\.\.\/features\/db\/DbView"\)\)/);
  expect(appSource).not.toMatch(/@codemirror|SqlEditor/);
  const split = screen.getByRole("button", { name: /Xem song song/ });
  const nav = screen.getByRole("button", { name: "Cơ sở dữ liệu" });
  expect(split.nextElementSibling).toBe(nav);
  await user.click(nav);
  await findRow("banhang");
  await user.click(split);
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  await user.type(await screen.findByRole("combobox"), "mở cơ sở dữ liệu");
  await user.click(within(screen.getByRole("group", { name: "Thao tác & cài đặt" })).getByRole("option", { name: /^Mở Cơ sở dữ liệu ·/ }));
  await findRow("banhang");
  await user.click(split);
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  await findRow("banhang");
});

// S-DB-5
test("offers both new connection modes when the connection list is empty", async () => {
  const api = new FakeApi();
  api.seed.dbConnections.length = 0;
  await openDb(api);
  expect(await screen.findByRole("heading", { name: "Chưa có kết nối PostgreSQL" })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Thêm kết nối PostgreSQL" }));
  expect(dialog.mock.lastCall?.[0]).toMatchObject({ connection: null, startWithUri: false });
  fireEvent.click(screen.getByRole("button", { name: "Dán chuỗi kết nối" }));
  expect(dialog.mock.lastCall?.[0]).toMatchObject({ connection: null, startWithUri: true });
});

// S-DB-2
test("browses the catalog lazily, filters loaded groups and opens objects with the keyboard", async () => {
  const { api, user } = await openDb();
  const database = await findRow("banhang");
  expect(api.calls.some(call => call.name === "dbSchemas")).toBe(false);
  database.focus();
  await user.keyboard("{ArrowRight}");
  expect(await findRow("pg_catalog")).toHaveAttribute("aria-expanded", "false");
  await user.keyboard("{ArrowDown}{ArrowRight}");
  expect(await findRow(/Bảng.*4/)).toHaveAttribute("aria-level", "3");
  await user.keyboard("{ArrowRight}{ArrowRight}{ArrowRight}{ArrowDown}{Enter}");
  expect(await screen.findByRole("tab", { name: /public.don_hang/ })).toBeInTheDocument();
  await expand(/Hàm.*2/);
  expect(row("tong_don_hang(ma_khach bigint)")).toBeInTheDocument();
  await expand("public");
  const filter = screen.getByRole("searchbox", { name: "Lọc bảng, view…" });
  await user.type(filter, "TỔNG_DON");
  expect(row("tong_don_hang(ma_don text)")).toBeInTheDocument();
  expect(screen.queryByRole("treeitem", { name: /^don_hang/ })).toBeNull();
  await user.click(row("tong_don_hang(ma_don text)"));
  expect(await screen.findByText(/CREATE FUNCTION public.tong_don_hang\(ma_don text\)/)).toBeInTheDocument();
  expect(screen.queryByRole("tab", { name: "Cấu trúc" })).toBeNull();
  expect(api.calls.filter(call => call.name === "dbObjects")).toHaveLength(1);
});

// S-DB-2, S-DB-5
test("shows relation structure, copies DDL and distinguishes the connection mode", async () => {
  await openDb();
  const copy = vi.spyOn(navigator.clipboard, "writeText");
  await openSchema();
  await expand(/Bảng.*4/);
  await expand(/^don_hang/);
  fireEvent.click(screen.getByRole("tab", { name: "Cấu trúc" }));
  expect(await screen.findByText("character varying(24)")).toBeInTheDocument();
  expect(screen.getByText("don_hang_khach_idx")).toBeInTheDocument();
  expect(screen.getByText("don_hang_khach_fk")).toBeInTheDocument();
  expect(screen.getByText("don_hang_bo_qua_cap_nhat_trung")).toBeInTheDocument();
  const readonly = screen.getByRole("tab", { name: /public.don_hang.*Chỉ đọc/ });
  expect(readonly.closest<HTMLElement>(".db-tab")?.hasAttribute("style")).toBe(false); // no connection colour is drawn (S-VI-13)
  fireEvent.click(screen.getByRole("tab", { name: "DDL" }));
  const ddl = await screen.findByText(/CREATE TABLE "?public"?\."?don_hang"?/);
  fireEvent.click(screen.getByRole("button", { name: "Sao chép" }));
  expect(copy).toHaveBeenCalledWith(ddl.textContent);
  fireEvent.click(screen.getByRole("button", { name: "Thử nghiệm cục bộ" }));
  await openSchema();
  await expand(/Bảng.*4/);
  await expand(/^don_hang/);
  const writable = screen.getByRole("tab", { name: /public.don_hang.*GHI/ });
  expect(writable.closest<HTMLElement>(".db-tab")?.hasAttribute("style")).toBe(false);
  fireEvent(writable, new MouseEvent("auxclick", { button: 1, bubbles: true }));
  expect(writable).not.toBeInTheDocument();
});

// S-DB-5
test("shows the translated connection failure with raw detail and retries it", async () => {
  const api = new FakeApi();
  const list = api.dbConnectionsList.bind(api);
  vi.spyOn(api, "dbConnectionsList").mockImplementationOnce(async () => {
    const saved = await list();
    api.dbFailNext = { kind: "connect", message: "connection refused (os error 10061)", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
    return saved;
  });
  await openDb(api);
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không kết nối được máy chủ" })).toBeInTheDocument();
  expect(alert.getByText("connection refused (os error 10061)")).toHaveClass("raw-detail");
  fireEvent.click(alert.getByRole("button", { name: "Thử lại" }));
  await findRow("banhang");
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-DB-5
test("starts each initial request once in Strict Mode and delays the tree skeleton", async () => {
  // The skeleton waits 150 ms before it shows. On a clock that runs by itself a loaded machine spent more than that on the role queries
  // between "the request started" and "no skeleton yet", so the assertion failed. The test owns the clock instead.
  // DbView is rendered itself: App loads it through a real import(), which a fake clock cannot wait for.
  vi.useFakeTimers();
  const api = new FakeApi();
  const databases = api.dbDatabases.bind(api);
  let release: () => void = () => {};
  const pending = new Promise<void>(resolve => { release = resolve; });
  const load = vi.spyOn(api, "dbDatabases").mockImplementation(async id => {
    await pending;
    return databases(id);
  });
  renderWithApi(<StrictMode><DbView /></StrictMode>, api);
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(load).toHaveBeenCalledTimes(1);
  expect(api.calls.filter(call => call.name === "dbConnectionsList")).toHaveLength(1);
  const view = within(screen.getByRole("region", { name: "Cơ sở dữ liệu" }));
  const skeleton = () => view.queryByRole("status", { name: "Đang tải cơ sở dữ liệu…" });
  expect(skeleton()).toBeNull();
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(skeleton()).toBeInTheDocument();
  await act(async () => {
    release();
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(row("banhang")).toBeInTheDocument();
  expect(skeleton()).toBeNull();
});

// S-DB-2, S-DB-5
test("retries an individual schema and collapses the tree on disconnect, then refreshes after deleting a connection", async () => {
  const { api } = await openDb();
  await expand("banhang");
  const schema = await findRow("public");
  api.dbFailNext = { kind: "database", message: "catalog unavailable", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
  fireEvent.click(schema);
  const problem = within(await screen.findByRole("alert"));
  expect(problem.getByText("catalog unavailable")).toBeInTheDocument();
  expect(row("public")).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(problem.getByRole("button", { name: "Thử lại" }));
  await expand(/Bảng.*4/);
  await expand("don_hang");
  const tab = await screen.findByRole("tab", { name: /public.don_hang/ });
  fireEvent.click(screen.getByRole("tab", { name: "Dữ liệu" }));
  const picker = screen.getByRole("button", { name: "Thao tác với Kho bán hàng (production)" });
  fireEvent.click(picker);
  fireEvent.click(screen.getByRole("menuitem", { name: "Ngắt kết nối" }));
  await within(screen.getByRole("tabpanel", { name: /public.don_hang/ })).findByRole("button", { name: "Kết nối lại" });
  expect(screen.queryByRole("tree")).toBeNull();
  expect(tab).toBeInTheDocument();
  expect(api.calls).toContainEqual({ name: "dbDisconnect", args: ["db-production"] });
  fireEvent.click(picker);
  fireEvent.click(screen.getByRole("menuitem", { name: "Sửa kết nối…" }));
  const props = dialog.mock.lastCall?.[0];
  expect(props?.connection?.id).toBe("db-production");
  await act(async () => {
    await api.dbConnectionDelete("db-production");
    props?.onDeleted("db-production");
  });
  await screen.findByRole("button", { name: "Thử nghiệm cục bộ" });
  expect(screen.queryByRole("tab", { name: /public.don_hang/ })).toBeNull();
  expect(api.calls.filter(call => call.name === "dbConnectionsList")).toHaveLength(2);
});

// S-DB-5
test("resizes the tree panel by keyboard, clamps the width and restores it on reopen", async () => {
  localStorage.removeItem("ac.db.panelWidth");
  await openDb();
  try {
    const handle = await screen.findByRole("separator", { name: "Độ rộng cây cơ sở dữ liệu" });
    expect(handle).toHaveAttribute("aria-valuenow", "280");
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(handle).toHaveAttribute("aria-valuenow", "288");
    for (let i = 0; i < 24; i++) fireEvent.keyDown(handle, { key: "ArrowLeft" });
    expect(handle).toHaveAttribute("aria-valuenow", "240");
    for (let i = 0; i < 24; i++) fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(handle).toHaveAttribute("aria-valuenow", "360");
    fireEvent.click(screen.getByRole("button", { name: /Xem song song/ }));
    expect(handle).toBeInTheDocument();
    expect(handle).not.toBeVisible();
    fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
    expect(await screen.findByRole("separator", { name: "Độ rộng cây cơ sở dữ liệu" })).toHaveAttribute("aria-valuenow", "360");
  } finally {
    localStorage.removeItem("ac.db.panelWidth");
  }
});

// ---- M20-T19: the database screen (S-VI-13) ----

// S-VI-13: the screen has one side panel, so the app sidebar is the rail while it is open.
test("db_view_shows_app_sidebar_as_rail: the sidebar folds in the view, Ctrl+B opens it there, and leaving gives it back", async () => {
  await ready();
  const app = () => document.querySelector(".app");
  expect(app()).not.toHaveClass("sidebar-collapsed");
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(app()).toHaveClass("sidebar-collapsed"));
  // Ctrl+B pins the sidebar open in the view, as it does in a narrow window, and pins it closed again.
  fireEvent.keyDown(window, { key: "b", ctrlKey: true });
  await waitFor(() => expect(app()).not.toHaveClass("sidebar-collapsed"));
  fireEvent.keyDown(window, { key: "b", ctrlKey: true });
  await waitFor(() => expect(app()).toHaveClass("sidebar-collapsed"));
  // Leaving the view gives back what the user had: here an explicit collapse, which stays.
  act(() => useUi.getState().setView("chat"));
  expect(app()).toHaveClass("sidebar-collapsed");
});

test("db_view_shows_app_sidebar_as_rail: only inside the view, and a pinned-open sidebar stays open", async () => {
  await ready();
  const app = () => document.querySelector(".app");
  fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(app()).toHaveClass("sidebar-collapsed"));
  act(() => useUi.getState().setView("chat"));
  await waitFor(() => expect(app()).not.toHaveClass("sidebar-collapsed"));
  act(() => useUi.setState({ sidebarPinnedOpen: true }));
  act(() => useUi.getState().setView("db"));
  expect(app()).not.toHaveClass("sidebar-collapsed");
});

// S-VI-13: the tree's header is the connection's name and its engine, with the refresh button in it.
test("tree_header_names_the_connection: the name, the engine word and the refresh button", async () => {
  const { api } = await openDb();
  const tree = await screen.findByRole("tree", { name: t("db.tree") });
  const header = document.querySelector<HTMLElement>(".db-tree-header")!;
  expect(header).not.toBeNull();
  expect(within(header).getByText(api.seed.dbConnections[0]!.name)).toBeInTheDocument();
  expect(within(header).getByText("PostgreSQL")).toBeInTheDocument();
  expect(within(header).getByRole("button", { name: t("db.catalog.refresh") })).toBeInTheDocument();
  expect(header).not.toHaveTextContent(t("db.tree")); // the old title is now only the tree's accessible name
  expect(tree).toBeInTheDocument();
});

// S-VI-13: the filter sits right under the header, not between the connections and the tree.
test("filter_sits_under_tree_header: header, then the filter, then the tree", async () => {
  await openDb();
  const filter = await screen.findByRole("searchbox", { name: t("db.filter") });
  const header = document.querySelector<HTMLElement>(".db-tree-header")!;
  const tree = screen.getByRole("tree", { name: t("db.tree") });
  expect(header.compareDocumentPosition(filter) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(filter.compareDocumentPosition(tree) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(header.nextElementSibling).toContainElement(filter);
  expect(filter.closest(".db-controls")).toBeNull();
  expect(screen.getByRole("region", { name: t("db.connection.listTitle") }).compareDocumentPosition(header) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

// S-VI-13: every empty state offers its action.
test("empty_states_offer_an_action: no connection offers Add, nothing open offers a new SQL tab", async () => {
  const none = new FakeApi();
  none.seed.dbConnections = [];
  const first = renderWithApi(<DbView />, none);
  const add = await screen.findByRole("button", { name: t("db.emptyAdd") });
  expect(add).toHaveClass("btn-default");
  first.unmount();
  const { api, user } = await openDb();
  const open = await screen.findByRole("button", { name: t("db.openSql") });
  expect(open).toHaveClass("btn-default");
  expect(screen.getByRole("heading", { name: t("db.choose") })).toBeInTheDocument();
  expect(screen.getByText(t("db.chooseHelp", { name: api.seed.dbConnections[0]!.name }))).toBeInTheDocument();
  await user.click(open);
  expect(await within(screen.getByRole("tablist", { name: t("db.tabs") })).findAllByRole("tab")).toHaveLength(1);
  expect(screen.queryByRole("button", { name: t("db.openSql") })).toBeNull();
});

test("empty_states_offer_an_action: the new SQL button waits while the connection is disconnected", async () => {
  const { user } = await openDb();
  await screen.findByRole("button", { name: t("db.openSql") });
  await user.click(screen.getByRole("button", { name: t("db.connection.actions", { name: "Kho bán hàng (production)" }) }));
  await user.click(await screen.findByRole("menuitem", { name: t("db.disconnect") }));
  await waitFor(() => expect(screen.getByRole("button", { name: t("db.openSql") })).toBeDisabled());
});

// S-VI-13: a connection's colour is not drawn on a tab, and the stylesheet has no stripe left.
test("no_connection_colour_is_drawn: no dot in the list, no colour on a tab, no stripe in the stylesheet", async () => {
  await openDb();
  await screen.findByRole("button", { name: "Kho bán hàng (production)" });
  expect(document.querySelector(".db-connection-dot")).toBeNull();
  expect(/db-connection-color/.test(dbStyles)).toBe(false);
  expect(/border-top:\s*3px/.test(dbStyles)).toBe(false);
  fireEvent.click(await screen.findByRole("button", { name: "Truy vấn mới" }));
  const tab = (await screen.findAllByRole("tab"))[0]!.closest<HTMLElement>(".db-tab")!;
  expect(tab.hasAttribute("style")).toBe(false);
});

// S-VI-13: the selected tab is underlined in the accent and the mode is text, never a chip.
test("selected_tab_is_underlined_and_the_mode_is_text: no chip in the tab strip", async () => {
  await openDb();
  fireEvent.click(await screen.findByRole("button", { name: "Truy vấn mới" }));
  const tab = (await screen.findAllByRole("tab"))[0]!;
  expect(tab).toHaveAttribute("aria-selected", "true");
  expect(/\.db-tab:has\(\[aria-selected="true"\]\)::after\s*\{[^}]*background:\s*var\(--selection-mark\)/.test(dbStyles)).toBe(true);
  const mode = within(tab).getByText("Chỉ đọc");
  expect(mode).toHaveClass("db-mode");
  expect(mode).not.toHaveClass("badge");
  expect(mode.querySelector("svg")).toBeNull();
  expect(/\.db-mode-write\s*\{[^}]*color:\s*var\(--destructive-text\);[^}]*font-weight:\s*600/.test(dbStyles)).toBe(true);
  expect(/\.db-mode(?:-write)?\s*\{[^}]*background/.test(dbStyles)).toBe(false);
});
