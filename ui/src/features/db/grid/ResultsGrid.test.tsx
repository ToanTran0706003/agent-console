import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { setLanguage } from "../../../i18n";
import { useSessions } from "../../../state/sessions";
import { useUnsent } from "../../../state/unsent";
import { mkSession } from "../../../test/factories";
import { useFlash } from "../../../ui/flash";
import { ResultsGrid } from "./ResultsGrid";

const columns = [{ name: "id", type_name: "int4" }, { name: "payload", type_name: "jsonb" }];
const rows = [["1", null], ["2", '{"items":[1,2]}']];
const clipboard = vi.fn<(value: string) => Promise<void>>();

function gridProps() { return { columns, rows, label: "Kết quả", hasMore: false }; }

function openMenuItem(name: string) {
  fireEvent.click(screen.getByRole("button", { name: "Thao tác kết quả" }));
  fireEvent.click(screen.getByRole("menuitem", { name }));
}

// S-DB-6
describe("results grid", () => {
  beforeEach(() => {
    clipboard.mockReset().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText: clipboard }, configurable: true });
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
  });

  afterEach(() => {
    useSessions.getState().reset();
    useUnsent.getState().reset();
    vi.restoreAllMocks();
    Reflect.deleteProperty(navigator, "clipboard");
  });

  // S-DB-16
  test("no_selection_has_no_highlight_and_menu_copies_all_loaded", () => {
    render(<ResultsGrid {...gridProps()} />);
    expect(screen.getAllByRole("gridcell").every(cell => cell.getAttribute("aria-selected") === "false")).toBe(true);
    openMenuItem("TSV");
    expect(clipboard).toHaveBeenLastCalledWith('id\tpayload\n1\t\n2\t"{""items"":[1,2]}"');
  });

  // S-DB-16
  test("pointerdown_keeps_cell_double_click_target_until_drag_starts", () => {
    render(<ResultsGrid {...gridProps()} />);
    const grid = screen.getByRole("grid");
    const capture = vi.fn();
    Object.defineProperty(grid, "setPointerCapture", { value: capture });
    const first = screen.getByRole("gridcell", { name: "1" });
    fireEvent.pointerDown(first, { pointerId: 8, button: 0, clientX: 80, clientY: 45 });
    expect(capture).not.toHaveBeenCalled();
    fireEvent.pointerMove(screen.getByRole("gridcell", { name: rows[1]![1]! }), { pointerId: 8, buttons: 1, clientX: 220, clientY: 80 });
    expect(capture).toHaveBeenCalledWith(8);
    fireEvent.pointerUp(grid, { pointerId: 8 });
  });

  // S-DB-16
  test("copy_menu_items_are_format_names", () => {
    render(<ResultsGrid {...gridProps()} />);
    fireEvent.click(screen.getByRole("button", { name: "Thao tác kết quả" }));
    for (const name of ["TSV", "CSV", "JSON", "Markdown"]) expect(screen.queryByRole("menuitem", { name })).not.toBeNull();
    expect(screen.queryByRole("menuitem", { name: /^INSERT/ })).not.toBeNull();
  });

  // S-DB-16
  test("english_copy_count_uses_singular_for_one_row", async () => {
    setLanguage("en");
    render(<ResultsGrid {...gridProps()} />);
    const first = screen.getByRole("gridcell", { name: "1" });
    fireEvent.click(first); fireEvent.keyDown(first, { key: "c", ctrlKey: true });
    await waitFor(() => expect(useFlash.getState().text).toBe("Copied 1 row"));
  });

  // S-DB-16
  test("ctrl_a_selects_all_loaded", () => {
    render(<ResultsGrid {...gridProps()} />);
    const first = screen.getByRole("gridcell", { name: "1" }); first.focus();
    fireEvent.keyDown(first, { key: "a", ctrlKey: true });
    expect(screen.getAllByRole("gridcell").every(cell => cell.getAttribute("aria-selected") === "true")).toBe(true);
  });

  // S-DB-16
  test("drag_selects_range", () => {
    render(<ResultsGrid {...gridProps()} />);
    const first = screen.getByRole("gridcell", { name: "1" });
    const last = screen.getByRole("gridcell", { name: rows[1]![1]! });
    Object.defineProperty(screen.getByRole("grid"), "setPointerCapture", { value: vi.fn() });
    fireEvent.pointerDown(first, { pointerId: 7, button: 0, clientX: 80, clientY: 45 });
    fireEvent.pointerMove(last, { pointerId: 7, buttons: 1, clientX: 220, clientY: 80 });
    fireEvent.pointerUp(last, { pointerId: 7 });
    expect(screen.getAllByRole("gridcell").every(cell => cell.getAttribute("aria-selected") === "true")).toBe(true);
  });

  // S-DB-16: holding a drag at the edge must include pages that arrive mid-drag.
  test("drag_edge_includes_newly_loaded_page", () => {
    const frames = new Map<number, FrameRequestCallback>(); let id = 0;
    vi.spyOn(window, "requestAnimationFrame").mockImplementation(callback => { frames.set(++id, callback); return id; });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(frame => { frames.delete(frame); });
    const { rerender } = render(<ResultsGrid {...gridProps()} />);
    const grid = screen.getByRole("grid");
    vi.spyOn(grid, "getBoundingClientRect").mockReturnValue({ top: 0, left: 0, right: 480, bottom: 280, width: 480, height: 280, x: 0, y: 0, toJSON() {} });
    Object.defineProperty(grid, "setPointerCapture", { value: vi.fn() });
    fireEvent.pointerDown(screen.getByRole("gridcell", { name: "1" }), { pointerId: 9, button: 0, clientX: 80, clientY: 45 });
    fireEvent.pointerMove(grid, { pointerId: 9, buttons: 1, clientX: 400, clientY: 275 });
    rerender(<ResultsGrid {...gridProps()} rows={[...rows, ["3", "third"], ["4", "fourth"]]} />);
    act(() => { const pending = [...frames.values()]; frames.clear(); pending.forEach(callback => callback(0)); });
    expect(screen.getByRole("gridcell", { name: "fourth" })).toHaveAttribute("aria-selected", "true");
    fireEvent.pointerUp(grid, { pointerId: 9 });
  });

  // S-DB-16
  test("ctrl_c_copies_tsv_with_headers", () => {
    render(<ResultsGrid {...gridProps()} />);
    const first = screen.getByRole("gridcell", { name: "1" }); fireEvent.click(first);
    fireEvent.keyDown(first, { key: "c", ctrlKey: true });
    expect(clipboard).toHaveBeenLastCalledWith("id\n1");
    fireEvent.keyDown(first, { key: "c", ctrlKey: true, shiftKey: true });
    expect(clipboard).toHaveBeenLastCalledWith("1");
  });

  // S-DB-16: query results have no source-table metadata in the current IPC.
  test("insert_disabled_with_reason_for_multi_table_result", () => {
    render(<ResultsGrid {...gridProps()} />);
    fireEvent.click(screen.getByRole("button", { name: "Thao tác kết quả" }));
    const insert = screen.queryByRole("menuitem", { name: /INSERT/ });
    expect(insert).not.toBeNull(); expect(insert).toBeDisabled();
    expect(screen.getByText("Chỉ có khi kết quả lấy từ một bảng")).toBeInTheDocument();
  });

  // S-DB-16
  test("large_copy_reports_count_and_stays_responsive", async () => {
    const wide = Array.from({ length: 6 }, (_, i) => ({ name: `c${i}`, type_name: "text" }));
    render(<ResultsGrid {...gridProps()} columns={wide} rows={Array.from({ length: 10_000 }, () => wide.map(() => "v"))} />);
    const first = screen.getAllByRole("gridcell")[0]!; first.focus();
    fireEvent.keyDown(first, { key: "a", ctrlKey: true }); fireEvent.keyDown(first, { key: "c", ctrlKey: true });
    expect(screen.queryByText("Đang sao chép…")).not.toBeNull(); expect(clipboard).not.toHaveBeenCalled();
    expect(document.querySelector(".db-grid-footer")!.children).toHaveLength(1);
    let responsive = false; await new Promise<void>(resolve => setTimeout(() => { responsive = true; resolve(); }, 0));
    expect(responsive).toBe(true);
    await waitFor(() => expect(clipboard).toHaveBeenCalledTimes(1), { timeout: 10_000 });
    expect(useFlash.getState().text).toContain("10.000");
    fireEvent.keyDown(first, { key: "c", ctrlKey: true });
    expect(screen.getByText("Đang sao chép…")).toBeInTheDocument();
    fireEvent.keyDown(first, { key: "Escape" });
    await new Promise(resolve => setTimeout(resolve, 50));
    expect(clipboard).toHaveBeenCalledTimes(1); expect(screen.queryByText("Đang sao chép…")).toBeNull();
  });

  test("windows 100,000 rows and the columns as the viewport scrolls", () => {
    const wide = Array.from({ length: 10 }, (_, i) => ({ name: `field_${i}`, type_name: "text" }));
    const large = Array.from({ length: 100_000 }, (_, i) => wide.map((_, col) => `${i}:${col}`));
    render(<ResultsGrid {...gridProps()} columns={wide} rows={large} />);
    const grid = screen.getByRole("grid", { name: "Kết quả" });
    expect(grid).toHaveAttribute("aria-rowcount", "100001");
    expect(grid).toHaveAttribute("aria-colcount", "11");
    expect(within(grid).getAllByRole("row").length).toBeLessThan(100);
    expect(within(grid).queryByRole("columnheader", { name: /field_9/ })).not.toBeInTheDocument();
    screen.getByRole("gridcell", { name: "0:0" }).focus();
    fireEvent.scroll(grid, { target: { scrollTop: 28 * 50_000, scrollLeft: 1_000 } });
    expect(screen.getByRole("gridcell", { name: "50000:9" }).closest('[role="row"]')).toHaveAttribute("aria-rowindex", "50002");
    expect(within(grid).queryByRole("columnheader", { name: /field_0/ })).not.toBeInTheDocument();
    expect(within(grid).getAllByRole("row").length).toBeLessThan(100);
    const tabStops = within(grid).getAllByRole("gridcell").filter(cell => cell.tabIndex === 0);
    expect(tabStops).toHaveLength(1);
    expect(tabStops[0]).toHaveFocus();
  });

  test("distinguishes SQL NULL and numeric cells and adjusts width one step with the keyboard", () => {
    render(<ResultsGrid {...gridProps()} />);
    expect(screen.getByRole("gridcell", { name: "NULL" })).toHaveClass("db-grid-null");
    expect(screen.getByRole("gridcell", { name: "1" })).toHaveClass("db-grid-number");
    const resize = screen.getByRole("separator", { name: "Đổi độ rộng cột id" });
    const initial = Number(resize.getAttribute("aria-valuenow"));
    resize.focus();
    fireEvent.keyDown(resize, { key: "ArrowRight" });
    expect(resize).toHaveAttribute("aria-valuenow", String(initial + 4));
    expect(resize.closest('[role="columnheader"]')).toHaveStyle({ width: `${initial + 4}px` });
  });

  // S-DB-6: a short-valued column is still wide enough for its name next to the resize gutter and sort mark
  test("sizes a column with short values to its header name", () => {
    const name = "khach_hang_id";
    render(<ResultsGrid columns={[{ name, type_name: "int8" }]} rows={[["1"], ["2"]]} label="Kết quả" hasMore={false} onSort={() => {}} />);
    const width = Number(screen.getByRole("separator", { name: `Đổi độ rộng cột ${name}` }).getAttribute("aria-valuenow"));
    expect(width).toBeGreaterThanOrEqual(48 + name.length * 8);
  });

  // S-DB-6
  test("exposes a sortable header with its active direction", () => {
    const onSort = vi.fn();
    render(<ResultsGrid {...gridProps()} sort={{ column: "id", direction: "ASC" }} onSort={onSort} />);
    const heading = screen.getByRole("columnheader", { name: /id/ });
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(within(heading).getByRole("img", { name: "Tăng dần" })).toBeInTheDocument();
    fireEvent.click(within(heading).getByRole("button", { name: /id/ }));
    expect(onSort).toHaveBeenCalledWith("id");
    fireEvent.click(within(heading).getByRole("separator"));
    expect(onSort).toHaveBeenCalledTimes(1);
  });

  // S-DB-6
  test.each([{ isComposing: true }, { keyCode: 229 }, { defaultPrevented: true }])(
    "ignores a resize arrow with %o",
    ({ defaultPrevented, ...ime }) => {
      render(<ResultsGrid {...gridProps()} />);
      const handle = screen.getByRole("separator", { name: "Đổi độ rộng cột id" });
      const initial = handle.getAttribute("aria-valuenow");
      const event = new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true, ...ime });
      if (defaultPrevented) event.preventDefault();
      fireEvent(handle, event);
      expect(handle).toHaveAttribute("aria-valuenow", initial);
    },
  );

  // S-DB-6
  test("leaves keys handled in capture to the app", () => {
    render(<div onKeyDownCapture={event => event.preventDefault()}><ResultsGrid {...gridProps()} /></div>);
    const cell = screen.getByRole("gridcell", { name: "1" });
    cell.focus();
    fireEvent.keyDown(cell, { key: "c", ctrlKey: true });
    fireEvent.keyDown(cell, { key: "ArrowRight" });
    expect.soft(clipboard).not.toHaveBeenCalled();
    expect(cell).toHaveFocus();
  });

  // S-DB-6
  test.each([{ ctrlKey: true }, { metaKey: true }, { altKey: true }])(
    "leaves arrow navigation with %o to the app",
    modifier => {
      render(<ResultsGrid {...gridProps()} />);
      const cell = screen.getByRole("gridcell", { name: "1" });
      cell.focus();
      expect(fireEvent.keyDown(cell, { key: "ArrowRight", ...modifier })).toBe(true);
      expect(cell).toHaveFocus();
    },
  );

  // S-DB-6
  test("moves focus from a scrolled-out resize handle to the visible Tab cell", () => {
    const wide = Array.from({ length: 10 }, (_, i) => ({ name: `field_${i}`, type_name: "text" }));
    render(<ResultsGrid {...gridProps()} columns={wide} rows={[wide.map(column => column.name)]} />);
    const grid = screen.getByRole("grid");
    const handle = screen.getByRole("separator", { name: "Đổi độ rộng cột field_0" });
    handle.focus();
    expect(handle).toHaveFocus();
    fireEvent.scroll(grid, { target: { scrollLeft: 80 } });
    expect(handle).toHaveFocus();
    fireEvent.scroll(grid, { target: { scrollLeft: 520 } });
    expect(handle).not.toBeInTheDocument();
    const cell = within(grid).getByRole("gridcell", { name: "field_5" });
    expect(cell).toHaveAttribute("tabindex", "0");
    expect(grid.contains(document.activeElement)).toBe(true);
    expect(cell).toHaveFocus();
  });

  // S-DB-6
  test("shows a shared column tooltip with the name and type", async () => {
    render(<ResultsGrid {...gridProps()} />);
    const header = screen.getByRole("columnheader", { name: /payload.*jsonb/ });
    expect(header).not.toHaveAttribute("title");
    fireEvent.pointerEnter(within(header).getByText("payload"), { pointerType: "mouse" });
    await waitFor(() => expect(screen.getByRole("tooltip")).toHaveTextContent("payload (jsonb)"));
  });

  // S-DB-6: keyboard users reach the full column name and type through the column's resize handle
  test("keyboard focus on a resize handle shows its column's full name and type", () => {
    render(<ResultsGrid {...gridProps()} />);
    const handle = screen.getByRole("separator", { name: /payload/ });
    act(() => handle.focus());
    expect(screen.getByRole("tooltip")).toHaveTextContent("payload (jsonb)");
  });

  // S-DB-6
  test("shows the row count in a shared tooltip", async () => {
    render(<ResultsGrid {...gridProps()} />);
    const count = screen.getByText("2 dòng");
    expect(count).not.toHaveAttribute("title");
    fireEvent.pointerEnter(count, { pointerType: "mouse" });
    await waitFor(() => expect(screen.getByRole("tooltip")).toHaveTextContent("2 dòng"));
  });

  // S-DB-6
  test("shows a shared session tooltip and keeps the button's accessible name", async () => {
    useSessions.getState().upsert(mkSession({ id: "first", title: "Phiên một" }));
    render(<ResultsGrid {...gridProps()} />);
    openMenuItem("Gửi cho agent…");
    const session = within(screen.getByRole("dialog")).getByRole("button", { name: "Phiên một" });
    expect(session).not.toHaveAttribute("title");
    fireEvent.pointerEnter(session, { pointerType: "mouse" });
    await waitFor(() => expect(screen.getByRole("tooltip")).toHaveTextContent("Phiên một"));
  });

  test("drags a column edge without measuring the rest of the loaded rows", () => {
    const data = Array.from({ length: 1001 }, () => ["1", "short"]);
    Object.defineProperty(data, 1000, { get: () => { throw new Error("read beyond the first page"); } });
    render(<ResultsGrid {...gridProps()} rows={data} />);
    const resize = screen.getByRole("separator", { name: "Đổi độ rộng cột id" });
    const capture = vi.fn();
    Object.defineProperty(resize, "setPointerCapture", { value: capture });
    const initial = Number(resize.getAttribute("aria-valuenow"));
    fireEvent.pointerDown(resize, { pointerId: 1, button: 0, clientX: 100 });
    fireEvent.pointerMove(resize, { pointerId: 1, clientX: 120 });
    fireEvent.pointerUp(resize, { pointerId: 1 });
    fireEvent.pointerMove(resize, { pointerId: 1, clientX: 140 });
    expect(capture).toHaveBeenCalledWith(1);
    expect(resize).toHaveAttribute("aria-valuenow", String(initial + 20));
  });

  test("expands JSON on Enter and Escape restores cell focus", () => {
    render(<ResultsGrid {...gridProps()} />);
    const cell = screen.getByRole("gridcell", { name: rows[1]![1]! });
    fireEvent.doubleClick(cell);
    expect(screen.getByRole("tree", { name: "Cây JSON" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Văn bản gốc" }));
    expect(screen.getByRole("region", { name: "Giá trị ô" }).querySelector("pre")?.textContent).toBe(rows[1]![1]);
    fireEvent.keyDown(screen.getByRole("button", { name: "Đóng" }), { key: "Escape" });
    expect(screen.queryByRole("region", { name: "Giá trị ô" })).not.toBeInTheDocument();
    expect(cell).toHaveFocus();
    fireEvent.keyDown(cell, { key: "Enter" });
    expect(screen.getByRole("region", { name: "Giá trị ô" })).toBeInTheDocument();
  });

  test("shows raw JSON without changing large numbers, duplicate keys or string escapes", () => {
    const raw = '{"n":9007199254740993,"n":1e10000,"s":"\\u0061"}';
    render(<ResultsGrid {...gridProps()} rows={[["1", raw]]} />);
    fireEvent.doubleClick(screen.getByRole("gridcell", { name: raw }));
    fireEvent.click(screen.getByRole("button", { name: "Văn bản gốc" }));
    expect(screen.getByRole("region", { name: "Giá trị ô" }).querySelector("pre")?.textContent).toBe(raw);
  });

  test("copies a range as TSV with empty NULLs, and a row number selects the full row", () => {
    render(<ResultsGrid {...gridProps()} />);
    const first = screen.getByRole("gridcell", { name: "1" });
    fireEvent.click(first);
    fireEvent.keyDown(first, { key: "ArrowRight", shiftKey: true });
    const sqlNull = screen.getByRole("gridcell", { name: "NULL" });
    expect(sqlNull).toHaveFocus();
    fireEvent.keyDown(sqlNull, { key: "c", ctrlKey: true });
    expect(clipboard).toHaveBeenLastCalledWith("id\tpayload\n1\t");
    const last = screen.getByRole("gridcell", { name: rows[1]![1]! });
    fireEvent.click(last, { shiftKey: true });
    fireEvent.keyDown(last, { key: "c", ctrlKey: true });
    expect(clipboard).toHaveBeenLastCalledWith('id\tpayload\n1\t\n2\t"{""items"":[1,2]}"');
    fireEvent.click(screen.getByRole("rowheader", { name: "Chọn dòng 2" }));
    fireEvent.keyDown(document.activeElement!, { key: "c", ctrlKey: true });
    expect(clipboard).toHaveBeenLastCalledWith('id\tpayload\n2\t"{""items"":[1,2]}"');
  });

  test("copies the whole result as CSV, JSON or Markdown including escaped values", () => {
    const data = [['a,"b"\nc', "left|right"], [null, ""]];
    render(<ResultsGrid {...gridProps()} rows={data} />);
    openMenuItem("CSV");
    expect(clipboard).toHaveBeenLastCalledWith('id,payload\r\n"a,""b""\nc",left|right\r\n,""');
    openMenuItem("JSON");
    expect(JSON.parse(clipboard.mock.lastCall![0])).toEqual([{ id: 'a,"b"\nc', payload: "left|right" }, { id: null, payload: "" }]);
    const grid = screen.getByRole("grid");
    fireEvent.contextMenu(grid, { clientX: 20, clientY: 30 });
    fireEvent.click(screen.getByRole("menuitem", { name: "Markdown" }));
    expect(clipboard).toHaveBeenLastCalledWith('| id | payload |\n| --- | --- |\n| a,"b"<br>c | left\\|right |\n|  |  |');
  });

  // S-DB-6
  test("opens result actions by keyboard from the first column header", async () => {
    const user = userEvent.setup();
    render(<ResultsGrid {...gridProps()} />);
    const header = screen.getByRole("columnheader", { name: "Số dòng" });
    const actions = within(header).queryByRole("button", { name: "Thao tác kết quả" });
    expect(actions).toBeInTheDocument();
    actions!.focus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("menuitem", { name: "CSV" })).toBeInTheDocument();
  });

  // S-DB-6
  test("distinguishes NULL from empty text and quotes edge spaces in a one-column CSV", () => {
    render(<ResultsGrid {...gridProps()} columns={[columns[0]!]} rows={[[" leading"], ["trailing "], [null], [""], [null]]} />);
    openMenuItem("CSV");
    expect(clipboard).toHaveBeenLastCalledWith('id\r\n" leading"\r\n"trailing "\r\n\r\n""\r\n\r\n');
  });

  test("preserves duplicate column names and values in JSON and uses English labels when requested", () => {
    setLanguage("en");
    render(<ResultsGrid {...gridProps()} columns={[columns[0]!, columns[0]!]} rows={[["1", null]]} />);
    expect(screen.getByText("1 row")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Result actions" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "JSON" }));
    expect(JSON.parse(clipboard.mock.lastCall![0])).toEqual({ columns: ["id", "id"], rows: [["1", null]] });
  });

  test("adds SQL and only 50 result rows to the selected session draft and confirms", () => {
    useSessions.getState().upsert(mkSession({ id: "first", title: "Phiên một" }));
    useSessions.getState().upsert(mkSession({ id: "second", title: "Phiên hai" }));
    useUnsent.getState().set("second", { text: "Bản nháp", attachments: ["keep.txt"] });
    const data = Array.from({ length: 51 }, (_, i) => [`row_${i + 1}`, null]);
    render(<ResultsGrid {...gridProps()} rows={data} sql="select id, payload from data" />);
    openMenuItem("Gửi cho agent…");
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Phiên hai" }));
    expect(useUnsent.getState().bySession.first).toBeUndefined();
    const draft = useUnsent.getState().bySession.second!;
    expect(draft.text).toContain("Bản nháp\n\n```sql\nselect id, payload from data\n```");
    expect(draft.text).toContain("| row\\_50 |  |");
    expect(draft.text).not.toContain("row\\_51");
    expect(draft.attachments).toEqual(["keep.txt"]);
    expect(useFlash.getState().text).toContain("Phiên hai");
  });

  test("requests once near the end of each loaded page and shows a loading skeleton", () => {
    const load = vi.fn();
    const props = { ...gridProps(), rows: Array.from({ length: 100 }, () => rows[0]!), hasMore: true, onLoadMore: load };
    const { rerender } = render(<ResultsGrid {...props} />);
    const grid = screen.getByRole("grid");
    expect(load).not.toHaveBeenCalled();
    fireEvent.scroll(grid, { target: { scrollTop: 28 * 90 } });
    fireEvent.scroll(grid);
    expect(load).toHaveBeenCalledTimes(1);
    rerender(<ResultsGrid {...props} loadingMore />);
    expect(screen.getByRole("status", { name: "Đang tải thêm dòng" })).toBeInTheDocument();
    rerender(<ResultsGrid {...props} rows={[...props.rows, ...props.rows]} />);
    fireEvent.scroll(grid, { target: { scrollTop: 28 * 190 } });
    expect(load).toHaveBeenCalledTimes(2);
    expect(screen.getByText("200 dòng · còn nữa")).toBeInTheDocument();
    rerender(<ResultsGrid {...props} hasMore={false} />);
    expect(load).toHaveBeenCalledTimes(2);
  });

  test("renders nothing for zero columns", () => {
    const { container } = render(<ResultsGrid {...gridProps()} columns={[]} />);
    expect(container).toBeEmptyDOMElement();
  });
});
