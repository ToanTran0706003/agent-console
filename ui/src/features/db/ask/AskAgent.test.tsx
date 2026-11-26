import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import App from "../../../app/App";
import "../DbView";
import { FakeApi } from "../../../ipc/fake";
import { renderWithApi } from "../../../test/render";
import { mkSession } from "../../../test/factories";
import { useSessions } from "../../../state/sessions";
import { useProjects } from "../../../state/projects";
import { useUi } from "../../../state/ui";
import { useUnsent } from "../../../state/unsent";
import { useDbWorkspace } from "../../../state/dbWorkspace";
import { MessageBubble } from "../../chat/MessageBubble";
import { AskAgentMenu, schemaForSql } from "./AskAgentMenu";
import { SessionPicker } from "./SessionPicker";
import { ResultsGrid } from "../grid/ResultsGrid";
import type { DbCatalog } from "../../../bindings/DbCatalog";

configure({ asyncUtilTimeout: 10_000 });
beforeEach(() => {
  localStorage.removeItem("ac.db.workspace");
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
const sql = 'SELECT id FROM "public"."don_hang"';
const session = mkSession({ id: "ask-chat", title: "Phân tích SQL" });

async function setup() {
  const api = new FakeApi(); const connection = api.seed.dbConnections[0]!;
  const catalog = await api.dbCatalog(connection.id, connection.database);
  const result = renderWithApi(<><AskAgentMenu connection={connection} database={connection.database} sql={sql}
    catalog={{ status: "ready", data: catalog }} /><div className="composer"><textarea aria-label="Bản nháp chat" /></div></>, api);
  api.sessions.push(session);
  act(() => { useSessions.getState().upsert(session); useDbWorkspace.getState().initialize(api.seed.dbConnections); });
  return { ...result, connection };
}
function explain() {
  fireEvent.click(screen.getByRole("button", { name: "Hỏi agent" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Giải thích câu lệnh" }));
}

// S-DB-17: SQL trivia cannot attach an unrelated table's schema to a question.
test("ask_schema_keeps_named_tables_and_fk_neighbours_only", () => {
  const relation = (name: string) => ({ name, kind: "table" as const, columns: [], foreign_keys: [], comment: null });
  const catalog: DbCatalog = { truncated: false, read_at: "now", schemas: [{ name: "odd.schema", functions: [], relations: [
    { ...relation('order"lines'), foreign_keys: [{ columns: ["customer"], ref_schema: "odd.schema", ref_table: "customers", ref_columns: ["id"] }] },
    relation("customers"), relation("private_audit"), relation("hidden_payroll"),
  ] }] };
  const text = schemaForSql(catalog, 'SELECT \'hidden_payroll\' FROM "odd.schema"."order""lines" -- JOIN "odd.schema".private_audit');
  expect(text).toContain('"order""lines"'); expect(text).toContain('"customers"');
  expect(text).not.toContain("private_audit"); expect(text).not.toContain("hidden_payroll");
});

// S-DB-17: a CTE or function with a table's name must not disclose that table's metadata.
test("ask_schema_distinguishes_ctes_and_functions_from_tables", () => {
  const catalog: DbCatalog = { truncated: false, read_at: "now", schemas: [{ name: "public", functions: [], relations:
    ["orders", "private_audit"].map(name => ({ name, kind: "table", columns: [], foreign_keys: [], comment: null })) }] };
  const cte = schemaForSql(catalog, "WITH private_audit AS (SELECT * FROM public.orders) SELECT * FROM private_audit");
  expect(cte).toContain('"orders"'); expect(cte).not.toContain('"private_audit"');
  expect(schemaForSql(catalog, "SELECT * FROM private_audit()")).not.toContain('"private_audit"');
  // A nonrecursive CTE's body can still name the real table that it shadows outside the body.
  expect(schemaForSql(catalog, "WITH private_audit AS (SELECT * FROM private_audit) SELECT * FROM private_audit")).toContain('"private_audit"');
});

// S-DB-17
test("ask_schema_includes_insert_target_with_column_list", () => {
  const catalog: DbCatalog = { truncated: false, read_at: "now", schemas: [{ name: "public", functions: [], relations:
    [{ name: "orders", kind: "table", columns: [], foreign_keys: [], comment: null }] }] };
  expect(schemaForSql(catalog, "INSERT INTO public.orders(id) VALUES (1)")).toContain('"orders"');
});

// S-DB-17: FROM in a scalar expression is not a table reference; grouped joins still include both tables.
test("ask_schema_distinguishes_expression_from_and_grouped_relations", () => {
  const catalog: DbCatalog = { truncated: false, read_at: "now", schemas: [{ name: "public", functions: [], relations:
    ["orders", "customers", "private_audit"].map(name => ({ name, kind: "table", columns: [], foreign_keys: [], comment: null })) }] };
  for (const expression of ["EXTRACT(year FROM private_audit)", "substring(private_audit FROM private_audit)", "trim(private_audit FROM private_audit)"]) {
    const schema = schemaForSql(catalog, `SELECT ${expression} FROM public.orders`);
    expect(schema).toContain('"orders"'); expect(schema).not.toContain('"private_audit"');
  }
  const grouped = schemaForSql(catalog, "SELECT * FROM (public.orders JOIN public.customers ON orders.id = customers.id)");
  expect(grouped).toContain('"orders"'); expect(grouped).toContain('"customers"'); expect(grouped).not.toContain('"private_audit"');
});

// S-DB-17: JOIN USING names columns; recursive WITH names are visible across its CTE bodies.
test("ask_schema_excludes_join_columns_and_recursive_cte_names", () => {
  const catalog: DbCatalog = { truncated: false, read_at: "now", schemas: [{ name: "public", functions: [], relations:
    ["orders", "customers", "private_audit"].map(name => ({ name, kind: "table", columns: [], foreign_keys: [], comment: null })) }] };
  expect.soft(schemaForSql(catalog, "SELECT * FROM public.orders JOIN public.customers USING (private_audit)")).not.toContain('"private_audit"');
  expect.soft(schemaForSql(catalog, "WITH RECURSIVE first_cte AS (SELECT * FROM private_audit), private_audit AS (SELECT * FROM public.orders) SELECT * FROM first_cte")).not.toContain('"private_audit"');
  expect(schemaForSql(catalog, "DELETE FROM public.orders USING public.customers WHERE orders.id = customers.id")).toContain('"customers"');
});

// S-DB-17
test("ask_agent_never_sends_or_runs", async () => {
  const { api } = await setup();
  const send = vi.spyOn(api, "sessionSend"); const run = vi.spyOn(api, "dbRun"); const catalog = vi.spyOn(api, "dbCatalog");
  explain(); fireEvent.click(await screen.findByRole("button", { name: /Phân tích SQL/ }));
  await waitFor(() => expect(useUnsent.getState().bySession[session.id]?.text).toContain(sql));
  expect(useUi.getState().currentSessionId).toBe(session.id); expect(useUi.getState().view).toBe("chat");
  await waitFor(() => expect(screen.getByRole("textbox", { name: "Bản nháp chat" })).toHaveFocus());
  expect(send).not.toHaveBeenCalled(); expect(run).not.toHaveBeenCalled(); expect(catalog).not.toHaveBeenCalled();
});

// S-DB-17
test("picker_lists_chat_sessions_recent_first", async () => {
  const api = new FakeApi(); const pick = vi.fn();
  renderWithApi(<SessionPicker onClose={() => {}} onPick={pick} />, api);
  const projects = await api.projectsList();
  act(() => {
    useProjects.getState().setAll(projects);
    for (const item of [mkSession({ id: "old", title: "Cũ", project_id: projects[0]!.id, updated_at: "2026-11-25T09:00:00Z" }),
      mkSession({ id: "new", title: "Mới", project_id: projects[0]!.id, agent: "codex", state: "working", updated_at: "2026-11-26T09:00:00Z" }),
      mkSession({ id: "terminal", title: "Không hiện terminal", mode: "terminal", updated_at: "2026-11-27T09:00:00Z" })]) useSessions.getState().upsert(item);
  });
  const dialog = within(screen.getByRole("dialog"));
  const newest = dialog.getByRole("button", { name: /Mới/ }); const older = dialog.getByRole("button", { name: /Cũ/ });
  expect(newest.compareDocumentPosition(older) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(dialog.queryByText("Không hiện terminal")).toBeNull();
  expect(dialog.getAllByText(projects[0]!.name).length).toBeGreaterThan(0);
  expect(dialog.getByText(/Codex/)).toBeInTheDocument(); expect(dialog.getByText(/tin nhắn sẽ xếp hàng/i)).toBeInTheDocument();
  fireEvent.change(dialog.getByRole("textbox", { name: "Lọc phiên chat" }), { target: { value: "Mới" } });
  expect(dialog.queryByRole("button", { name: /Cũ/ })).toBeNull();
  fireEvent.click(dialog.getByRole("button", { name: /Mới/ })); expect(pick).toHaveBeenCalledWith("new", "Mới");
});

// S-DB-17
test("no_chat_session_offers_create", () => {
  renderWithApi(<SessionPicker onClose={() => {}} onPick={() => {}} />);
  act(() => useSessions.getState().upsert(mkSession({ mode: "terminal" })));
  expect(screen.getByText("Chưa có phiên chat")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Tạo phiên mới" }));
  expect(useUi.getState().createDialog.open).toBe(true);
});

// S-DB-16, S-DB-17: sharing the picker must preserve the result-send context.
test("results_picker_has_result_title_and_never_sends_automatically", async () => {
  const api = new FakeApi(); const send = vi.spyOn(api, "sessionSend"); const run = vi.spyOn(api, "dbRun");
  renderWithApi(<ResultsGrid columns={[{ name: "id", type_name: "int4" }]} rows={[["1"]]} hasMore={false} label="Kết quả thử" sql="SELECT 1" />, api);
  fireEvent.click(screen.getByRole("button", { name: "Thao tác kết quả" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Gửi cho agent…" }));
  expect(screen.getByRole("dialog", { name: "Chọn phiên chat nhận kết quả" })).toBeInTheDocument();
  expect(send).not.toHaveBeenCalled(); expect(run).not.toHaveBeenCalled();
});

// S-DB-17
test("fix_disabled_without_error", async () => {
  await setup(); fireEvent.click(screen.getByRole("button", { name: "Hỏi agent" }));
  expect(screen.getByRole("menuitem", { name: /^Sửa lỗi/ })).toBeDisabled();
  expect(screen.getByText("Chỉ dùng sau khi chạy gặp lỗi")).toBeInTheDocument();
});

// S-DB-17
test("draft_appended_not_replaced", async () => {
  await setup(); act(() => useUnsent.getState().set(session.id, { text: "Giữ bản nháp của tôi", attachments: ["attachment-kept"] }));
  explain(); fireEvent.click(await screen.findByRole("button", { name: /Phân tích SQL/ }));
  await waitFor(() => expect(useUnsent.getState().bySession[session.id]?.text).toContain(sql));
  expect(useUnsent.getState().bySession[session.id]?.text).toMatch(/^Giữ bản nháp của tôi\n\n/);
  expect(useUnsent.getState().bySession[session.id]?.attachments).toEqual(["attachment-kept"]);
});

// S-DB-17
test("open_sql_from_reply_opens_unrun_tab", async () => {
  const { api, rerender, connection } = await setup(); const run = vi.spyOn(api, "dbRun"); const send = vi.spyOn(api, "sessionSend");
  explain(); fireEvent.click(await screen.findByRole("button", { name: /Phân tích SQL/ }));
  await waitFor(() => expect(useUnsent.getState().bySession[session.id]?.text).toContain(sql));
  act(() => useDbWorkspace.getState().update(w => ({ ...w, currentConnectionId: "db-local" })));
  rerender(<MessageBubble side="other" first last sessionId={session.id} text={'```sql\nSELECT 42\n```'} />);
  fireEvent.click(screen.getByRole("button", { name: "Mở trong Cơ sở dữ liệu" }));
  await waitFor(() => expect(useDbWorkspace.getState().workspace.tabs.at(-1)).toMatchObject({ kind: "query", sql: "SELECT 42", connectionId: connection.id, database: connection.database }));
  expect(useUi.getState().view).toBe("db"); expect(run).not.toHaveBeenCalled(); expect(send).not.toHaveBeenCalled();
  const first = useDbWorkspace.getState().workspace.activeTabId;
  rerender(<MessageBubble side="other" first last sessionId="no-origin" text={'```sql\nSELECT 7\n```'} />);
  fireEvent.click(screen.getByRole("button", { name: "Mở trong Cơ sở dữ liệu" }));
  await waitFor(() => expect(useDbWorkspace.getState().workspace.activeTabId).not.toBe(first));
  expect(useDbWorkspace.getState().workspace.tabs.at(-1)).toMatchObject({ connectionId: connection.id, sql: "SELECT 7" });
  expect(run).not.toHaveBeenCalled();
});

// S-DB-17: the actual toolbar retains the failed statement, not the subsequently edited text.
test("fix_uses_failed_sql_and_focuses_real_composer_without_sending", async () => {
  const api = new FakeApi(); api.sessions.push(session);
  const run = vi.spyOn(api, "dbRun").mockRejectedValueOnce({ kind: "query", message: "missing_column", sqlstate: "42703",
    position: 8, hint: "Use id", detail: "private-row-value", rejection: null });
  const send = vi.spyOn(api, "sessionSend");
  renderWithApi(<App />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Cơ sở dữ liệu" }));
  fireEvent.click(await screen.findByRole("button", { name: "Truy vấn mới" }));
  const editor = await screen.findByRole("textbox", { name: "Trình soạn SQL" });
  const view = EditorView.findFromDOM(editor)!;
  const failedSql = "SELECT missing_column FROM public.don_hang";
  act(() => view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: failedSql } }));
  fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
  await waitFor(() => expect(run).toHaveBeenCalledTimes(1));
  await waitFor(() => expect(screen.getByRole("button", { name: "Hỏi agent" })).toBeEnabled());
  act(() => view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "SELECT 987654321" } }));
  fireEvent.click(screen.getByRole("button", { name: "Hỏi agent" }));
  fireEvent.click(screen.getByRole("menuitem", { name: /^Sửa lỗi/ }));
  fireEvent.click(await screen.findByRole("button", { name: /Phân tích SQL/ }));
  await waitFor(() => expect(document.querySelector(".composer textarea")).toHaveFocus());
  const draft = useUnsent.getState().bySession[session.id]!.text;
  for (const part of [failedSql, "42703", "missing_column", "Use id", '"public"."don_hang"']) expect(draft).toContain(part);
  expect(draft).not.toContain("987654321"); expect(draft).not.toContain("private-row-value");
  expect(send).not.toHaveBeenCalled(); expect(run).toHaveBeenCalledTimes(1);
});

// S-DB-17
test("write_requires_description_then_appends_full_catalog_without_running", async () => {
  const { api } = await setup(); const run = vi.spyOn(api, "dbRun");
  fireEvent.click(screen.getByRole("button", { name: "Hỏi agent" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Viết SQL từ mô tả" }));
  const choose = screen.getByRole("button", { name: "Chọn phiên chat" });
  expect(choose).toBeDisabled();
  fireEvent.change(screen.getByRole("textbox", { name: "Mô tả điều bạn cần" }), { target: { value: "Doanh thu theo tháng" } });
  fireEvent.click(choose); fireEvent.click(await screen.findByRole("button", { name: /Phân tích SQL/ }));
  const draft = useUnsent.getState().bySession[session.id]!.text;
  expect(draft).toContain("Doanh thu theo tháng"); expect(draft).toContain('"public"."don_hang"');
  expect(run).not.toHaveBeenCalled();
});

// S-DB-17: no second catalog request; the picker follows the supplied cache's retry state.
test("catalog_loading_and_error_block_selection_until_ready", async () => {
  const { api, connection, rerender } = await setup(); const retry = vi.fn();
  const catalog = await api.dbCatalog(connection.id, connection.database);
  rerender(<AskAgentMenu connection={connection} database={connection.database} sql={sql} catalog={{ status: "loading" }} onCatalogRefresh={retry} />);
  explain(); expect(await screen.findByRole("button", { name: /Phân tích SQL/ })).toBeDisabled();
  rerender(<AskAgentMenu connection={connection} database={connection.database} sql={sql} catalog={{ status: "error", error: new Error("catalog unavailable") }} onCatalogRefresh={retry} />);
  fireEvent.click(await screen.findByRole("button", { name: "Thử lại" })); expect(retry).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: /Phân tích SQL/ })).toBeDisabled();
  rerender(<AskAgentMenu connection={connection} database={connection.database} sql={sql} catalog={{ status: "ready", data: catalog }} onCatalogRefresh={retry} />);
  expect(screen.getByRole("button", { name: /Phân tích SQL/ })).toBeEnabled();
});

// S-DB-17
test("reply_without_origin_uses_current_connection_and_failed_list_leaves_workspace_untouched", async () => {
  const { api, rerender } = await setup(); const run = vi.spyOn(api, "dbRun");
  act(() => useDbWorkspace.getState().update(w => ({ ...w, currentConnectionId: "db-local", selectedDatabase: { "db-local": "sandbox" } })));
  rerender(<MessageBubble side="other" first last sessionId="without-origin" text={'```SQL\nSELECT 7\n```'} />);
  fireEvent.click(screen.getByRole("button", { name: "Mở trong Cơ sở dữ liệu" }));
  await waitFor(() => expect(useDbWorkspace.getState().workspace.tabs.at(-1)).toMatchObject({ sql: "SELECT 7", connectionId: "db-local", database: "sandbox" }));
  const before = useDbWorkspace.getState().workspace;
  vi.spyOn(api, "dbConnectionsList").mockRejectedValueOnce(new Error("unavailable"));
  fireEvent.click(screen.getByRole("button", { name: "Mở trong Cơ sở dữ liệu" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Mở trong Cơ sở dữ liệu" })).toBeEnabled());
  expect(useDbWorkspace.getState().workspace).toBe(before); expect(run).not.toHaveBeenCalled();
});
