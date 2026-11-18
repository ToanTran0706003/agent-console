import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { expect, test, vi } from "vitest";
import appSource from "../../app/App.tsx?raw";
import App from "../../app/App";
import dbStyles from "./db.css?raw";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import type { ConnectionDialog } from "./ConnectionDialog";

const dialog = vi.hoisted(() => vi.fn<typeof ConnectionDialog>(() => null));
vi.mock("./ConnectionDialog", () => ({ ConnectionDialog: dialog }));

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
  await screen.findByText("character varying(24)");
}

function connectionAction(name: string) {
  fireEvent.click(screen.getByRole("button", { name: "Kho bán hàng (production)" }));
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
  }
});

// S-DB-5
test("keyboard tab close focuses the active tab and then the first tree row", async () => {
  const { user } = await openDb();
  await openTable();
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
  await user.click(screen.getByRole("option", { name: /^Mở Cơ sở dữ liệu ·/ }));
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
test("shows relation structure, copies DDL and distinguishes the connection mode and colour", async () => {
  const { api } = await openDb();
  const copy = vi.spyOn(navigator.clipboard, "writeText");
  await openSchema();
  await expand(/Bảng.*4/);
  await expand(/^don_hang/);
  expect(await screen.findByText("character varying(24)")).toBeInTheDocument();
  expect(screen.getByText("don_hang_khach_idx")).toBeInTheDocument();
  expect(screen.getByText("don_hang_khach_fk")).toBeInTheDocument();
  expect(screen.getByText("don_hang_bo_qua_cap_nhat_trung")).toBeInTheDocument();
  const readonly = screen.getByRole("tab", { name: /public.don_hang.*Chỉ đọc/ });
  expect(readonly.closest<HTMLElement>(".db-tab")?.style.getPropertyValue("--db-connection-color")).toBe(api.seed.dbConnections[0]!.color);
  fireEvent.click(screen.getByRole("tab", { name: "DDL" }));
  const ddl = await screen.findByText(/CREATE TABLE "?public"?\."?don_hang"?/);
  fireEvent.click(screen.getByRole("button", { name: "Sao chép" }));
  expect(copy).toHaveBeenCalledWith(ddl.textContent);
  fireEvent.click(screen.getByRole("button", { name: "Kho bán hàng (production)" }));
  fireEvent.click(screen.getByRole("menuitemradio", { name: "Thử nghiệm cục bộ" }));
  await openSchema();
  await expand(/Bảng.*4/);
  await expand(/^don_hang/);
  const writable = screen.getByRole("tab", { name: /public.don_hang.*GHI/ });
  expect(writable.closest<HTMLElement>(".db-tab")?.style.getPropertyValue("--db-connection-color")).toBe(api.seed.dbConnections[1]!.color);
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
  const api = new FakeApi();
  const databases = api.dbDatabases.bind(api);
  let release: () => void = () => {};
  const pending = new Promise<void>(resolve => { release = resolve; });
  const load = vi.spyOn(api, "dbDatabases").mockImplementation(async id => {
    await pending;
    return databases(id);
  });
  renderWithApi(<StrictMode><App /></StrictMode>, api);
  fireEvent.click(await screen.findByRole("button", { name: "Cơ sở dữ liệu" }));
  await waitFor(() => expect(load).toHaveBeenCalled());
  expect(load).toHaveBeenCalledTimes(1);
  expect(api.calls.filter(call => call.name === "dbConnectionsList")).toHaveLength(1);
  const view = within(screen.getByRole("region", { name: "Cơ sở dữ liệu" }));
  expect(view.queryByRole("status", { name: "Đang tải cơ sở dữ liệu…" })).toBeNull();
  expect(await view.findByRole("status", { name: "Đang tải cơ sở dữ liệu…" })).toBeInTheDocument();
  await act(async () => release());
  await findRow("banhang");
  expect(view.queryByRole("status", { name: "Đang tải cơ sở dữ liệu…" })).toBeNull();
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
  const picker = screen.getByRole("button", { name: "Kho bán hàng (production)" });
  fireEvent.click(picker);
  fireEvent.click(screen.getByRole("menuitem", { name: "Ngắt kết nối" }));
  await screen.findByRole("button", { name: "Kết nối lại" });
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
    await waitFor(() => expect(handle).not.toBeInTheDocument());
    fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
    expect(await screen.findByRole("separator", { name: "Độ rộng cây cơ sở dữ liệu" })).toHaveAttribute("aria-valuenow", "360");
  } finally {
    localStorage.removeItem("ac.db.panelWidth");
  }
});
