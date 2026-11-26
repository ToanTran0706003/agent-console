import { useEffect, useLayoutEffect, useMemo, useRef, useState, type JSX, type KeyboardEvent, type PointerEvent } from "react";
import type { DbColumnMeta } from "../../../bindings/DbColumnMeta";
import { useT } from "../../../i18n";
import { useSessions } from "../../../state/sessions";
import { useUnsent } from "../../../state/unsent";
import { copy } from "../../../ui/copy";
import { flash } from "../../../ui/flash";
import { composing } from "../../../ui/hotkeys";
import { Icon } from "../../../ui/Icon";
import { Menu, type MenuItem } from "../../../ui/Menu";
import { Modal } from "../../../ui/Modal";
import { Tooltip } from "../../../ui/Tooltip";
import { formatResult, sqlBlock } from "./resultFormats";
import { RowStore } from "../resultPaging";
import { copySelection, copySelectionParts, type CopyFormat } from "./copyFormats";
import { GridFind, useGridFind } from "./GridFind";
import { ValuePanel } from "./ValuePanel";
import "./results-grid.css";

// Mount ResultsGrid with a key per run to reset paging for each new result.
export type GridSort = { column: string; direction: "ASC" | "DESC" };

type Props = {
  columns: DbColumnMeta[];
  rows: (string | null)[][] | RowStore;
  table?: string;
  quickFilters?: Record<string, string>;
  initialQuickFocus?: string;
  onQuickFilterChange?(column: string, value: string): void;
  onQuickFilterApply?(column: string, clear: boolean, input: HTMLInputElement): void;
  hasMore: boolean;
  loadingMore?: boolean;
  onLoadMore?(): void;
  sort?: GridSort;
  onSort?(column: string): void;
  sortDisabled?: boolean;
  sql?: string;
  label: string;
};

const ROW_HEIGHT = 28;
const HEADER_HEIGHT = 36;
const ROW_NUMBER_WIDTH = 64;
const MIN_WIDTH = 80;
const MAX_INITIAL_WIDTH = 320;
const MAX_WIDTH = 1600;
const WIDTH_STEP = 4;
const COLUMN_CHROME = 24;
const HEADER_CHROME = 48;
const ESTIMATED_CHAR_WIDTH = 8;
const PAGE_SIZE = 1000;
const ROW_OVERSCAN = 4;
const COL_OVERSCAN = 1;
const LOAD_AHEAD = 4;
const NUMBERS = new Set(["int2", "int4", "int8", "numeric", "float4", "float8", "oid"]);
const MOVES = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] } as const;

type Cell = { row: number; col: number };
type Selection = { anchor: Cell; end: Cell; wholeRow?: boolean };
export type GridSelection = Selection | null;
type Viewport = { top: number; left: number; height: number; width: number };
type MenuPosition = { anchor: HTMLElement } | { point: { x: number; y: number } };
const origin = { row: 0, col: 0 };
const emptyViewport = { top: 0, left: 0, height: 0, width: 0 };
const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(max, value));
const sameCell = (a: Cell, b: Cell) => a.row === b.row && a.col === b.col;

function initialWidth(column: DbColumnMeta, rows: RowStore, index: number) {
  let chars = 0;
  // Only inspect the first page. A single very long value is enough to reach the cap.
  const limit = Math.min(PAGE_SIZE, rows.length);
  const charLimit = (MAX_INITIAL_WIDTH - COLUMN_CHROME) / ESTIMATED_CHAR_WIDTH;
  for (let row = 0; row < limit && chars < charLimit; row++) {
    const value = rows.row(row)[index];
    if (value != null) chars = Math.max(chars, value.length);
  }
  // The header also holds the resize gutter and the sort mark, so its text needs more room than a cell's.
  const header = HEADER_CHROME + Math.max(column.name.length, column.type_name.length) * ESTIMATED_CHAR_WIDTH;
  const estimate = Math.max(header, COLUMN_CHROME + chars * ESTIMATED_CHAR_WIDTH);
  return clamp(Math.ceil(estimate / WIDTH_STEP) * WIDTH_STEP, MIN_WIDTH, MAX_INITIAL_WIDTH);
}

/** Lower bound on prefix widths: bounded work even when a query has many columns. */
function columnEdge(offsets: number[], x: number, inclusive: boolean) {
  let low = 0;
  let high = offsets.length - 1;
  while (low < high) {
    const mid = Math.floor((low + high) / 2);
    const edge = offsets[mid]!;
    if (edge < x || (!inclusive && edge === x)) low = mid + 1;
    else high = mid;
  }
  return low;
}

function range(selection: Selection) {
  const { anchor, end } = selection;
  return {
    top: Math.min(anchor.row, end.row), bottom: Math.max(anchor.row, end.row),
    left: Math.min(anchor.col, end.col), right: Math.max(anchor.col, end.col),
  };
}

export function ResultsGrid(props: Props): JSX.Element {
  if (props.columns.length === 0) return <></>;
  return <Grid {...props} />;
}

function Grid({ columns, rows: source, table, quickFilters, initialQuickFocus, onQuickFilterChange, onQuickFilterApply, hasMore, loadingMore, onLoadMore, sort, onSort, sortDisabled, sql, label }: Props) {
  const t = useT();
  const rows = useMemo(() => source instanceof RowStore ? source : new RowStore(source), [source]);
  const viewport = useRef<HTMLDivElement>(null);
  const headerHeight = HEADER_HEIGHT + (onQuickFilterApply ? 32 : 0);
  const pendingFocus = useRef(false);
  const quickFocus = useRef(initialQuickFocus);
  const pendingResizeFocus = useRef<Element | null>(null);
  const requestedLength = useRef<number | undefined>(undefined);
  const drag = useRef<{ pointer: number; x: number; width: number } | undefined>(undefined);
  const [view, setView] = useState(emptyViewport);
  const [widths, setWidths] = useState<Record<number, { name: string; type: string; width: number }>>({});
  const [selection, setSelection] = useState<Selection>({ anchor: origin, end: origin });
  const [hasSelection, setHasSelection] = useState(false);
  const [copying, setCopying] = useState(false);
  const copyJob = useRef(0);
  const cellDrag = useRef<{ pointer: number; anchor: Cell; start: Cell; captured: boolean; x: number; y: number; frame: number } | undefined>(undefined);
  const [expanded, setExpanded] = useState<Cell>();
  const [menu, setMenu] = useState<MenuPosition>();
  const [picking, setPicking] = useState(false);
  const [finding, setFinding] = useState(0);
  const [findQuery, setFindQuery] = useState("");
  const [findIndex, setFindIndex] = useState(0);
  const { matches, searching } = useGridFind(rows, columns.length, findQuery, finding > 0);
  const matchSet = useMemo(() => new Set(matches), [matches]);
  const matchCell = (index: number) => ({ row: Math.floor(matches[index]! / columns.length), col: matches[index]! % columns.length });
  const revealFind = useRef(false);
  useLayoutEffect(() => {
    if (searching) { setFindIndex(0); revealFind.current = true; }
    else if (revealFind.current) { revealFind.current = false; if (matches.length) reveal(matchCell(0)); }
  }, [matches, searching]);
  useEffect(() => () => { copyJob.current++; if (cellDrag.current) cancelAnimationFrame(cellDrag.current.frame); }, []);

  const initialWidths = useMemo(() => columns.map((column, index) => initialWidth(column, rows, index)), [columns, rows]);
  const layout = useMemo(() => {
    const offsets = [0];
    const sizes = columns.map((column, index) => {
      const override = widths[index];
      const width = override?.name === column.name && override.type === column.type_name
        ? override.width : initialWidths[index]!;
      offsets.push(offsets[index]! + width);
      return width;
    });
    return { offsets, sizes, width: ROW_NUMBER_WIDTH + offsets.at(-1)! };
  }, [columns, initialWidths, widths]);
  useLayoutEffect(() => {
    const current = cellDrag.current;
    if (current) {
      cancelAnimationFrame(current.frame);
      current.frame = requestAnimationFrame(dragSelection);
    }
  }, [rows, layout]);

  function readViewport(el: HTMLDivElement) {
    const next = { top: el.scrollTop, left: el.scrollLeft, height: el.clientHeight, width: el.clientWidth };
    setView(old => old.top === next.top && old.left === next.left && old.height === next.height && old.width === next.width ? old : next);
  }

  useLayoutEffect(() => {
    const el = viewport.current!;
    const update = () => readViewport(el);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const visibleRow = clamp(Math.floor(view.top / ROW_HEIGHT), 0, Math.max(0, rows.length - 1));
  const rowEndVisible = Math.ceil((view.top + Math.max(0, view.height - headerHeight)) / ROW_HEIGHT);
  const rowStart = Math.max(0, visibleRow - ROW_OVERSCAN);
  const rowEnd = Math.min(rows.length, Math.max(visibleRow + 1, rowEndVisible) + ROW_OVERSCAN);
  const visibleCol = clamp(columnEdge(layout.offsets, view.left, false) - 1, 0, columns.length - 1);
  const colStart = Math.max(0, visibleCol - COL_OVERSCAN);
  const colEndVisible = columnEdge(layout.offsets, view.left + Math.max(0, view.width - ROW_NUMBER_WIDTH), true);
  const colEnd = Math.min(columns.length, Math.max(visibleCol + 1, colEndVisible) + COL_OVERSCAN);
  const columnIndices = Array.from({ length: colEnd - colStart }, (_, i) => i + colStart);
  const { end } = selection;
  const endVisible = end.row >= visibleRow && end.row < Math.min(rows.length, Math.max(visibleRow + 1, rowEndVisible)) &&
    end.col >= visibleCol && end.col < Math.max(visibleCol + 1, colEndVisible);
  const tabCell = endVisible ? end : { row: visibleRow, col: visibleCol };
  const bounds = selection.wholeRow ? { top: end.row, bottom: end.row, left: 0, right: columns.length - 1 } : range(selection);
  const selected = (row: number, col: number) => hasSelection && row >= bounds.top && row <= bounds.bottom && col >= bounds.left && col <= bounds.right;

  useEffect(() => {
    if (!hasMore || (requestedLength.current !== undefined && rows.length < requestedLength.current)) requestedLength.current = undefined;
    if (!hasMore || loadingMore || !onLoadMore || view.height <= headerHeight ||
        rowEndVisible + LOAD_AHEAD < rows.length || requestedLength.current === rows.length) return;
    requestedLength.current = rows.length;
    onLoadMore();
  }, [hasMore, loadingMore, onLoadMore, rowEndVisible, rows.length, view.height, headerHeight]);

  function focusCell(cell: Cell) {
    const el = viewport.current!;
    const target = el.querySelector<HTMLElement>(`[data-cell="${cell.row}:${cell.col}"]`);
    (target ?? el).focus({ preventScroll: true });
  }

  useLayoutEffect(() => {
    const handle = pendingResizeFocus.current;
    pendingResizeFocus.current = null;
    if (pendingFocus.current || (handle && !handle.isConnected && document.activeElement === document.body)) {
      pendingFocus.current = false;
      focusCell(tabCell);
    }
  });

  function reveal(cell: Cell) {
    const el = viewport.current!;
    const y = cell.row * ROW_HEIGHT;
    const bodyHeight = Math.max(ROW_HEIGHT, el.clientHeight - headerHeight);
    if (y < el.scrollTop) el.scrollTop = y;
    else if (y + ROW_HEIGHT > el.scrollTop + bodyHeight) el.scrollTop = y + ROW_HEIGHT - bodyHeight;
    const x = layout.offsets[cell.col]!;
    const end = layout.offsets[cell.col + 1]!;
    const bodyWidth = Math.max(0, el.clientWidth - ROW_NUMBER_WIDTH);
    if (x < el.scrollLeft || end - x > bodyWidth) el.scrollLeft = x;
    else if (end > el.scrollLeft + bodyWidth) el.scrollLeft = end - bodyWidth;
    readViewport(el);
  }

  useLayoutEffect(() => {
    const name = quickFocus.current;
    if (name === undefined) return;
    const col = columns.findIndex(column => column.name === name);
    if (col < 0) { quickFocus.current = undefined; return; }
    reveal({ row: 0, col });
    const input = Array.from(viewport.current!.querySelectorAll<HTMLInputElement>("[data-quick-column]"))
      .find(input => input.dataset.quickColumn === name);
    if (input) { quickFocus.current = undefined; input.focus({ preventScroll: true }); }
  });

  function choose(cell: Cell, extendFrom?: Cell) {
    setHasSelection(true);
    setSelection(current => ({
      anchor: extendFrom && sameCell(extendFrom, current.end) ? current.anchor : extendFrom ?? cell,
      end: cell,
    }));
    pendingFocus.current = true;
    reveal(cell);
  }

  function selectRow(row: number, col: number) {
    setHasSelection(true);
    const cell = { row, col };
    setSelection({ anchor: cell, end: cell, wholeRow: true });
    pendingFocus.current = true;
    reveal(cell);
  }

  function expand(cell: Cell) {
    setHasSelection(true);
    setSelection({ anchor: cell, end: cell });
    setExpanded(cell);
  }

  function closePreview() {
    setExpanded(undefined);
    if (expanded && expanded.row < rows.length && expanded.col < columns.length) choose(expanded);
    else focusCell(tabCell);
  }

  function moveFind(direction: number) {
    if (!matches.length) return;
    const index = (findIndex + direction + matches.length) % matches.length;
    setFindIndex(index); reveal(matchCell(index));
  }
  function closeFind() {
    setFinding(0); setFindQuery("");
    choose(matches.length ? matchCell(Math.min(findIndex, matches.length - 1)) : selection.end);
  }

  function onGridKey(e: KeyboardEvent<HTMLDivElement>) {
    const target = e.target as HTMLElement;
    if (target.closest("input, textarea, [contenteditable=true]")) return;
    if (e.defaultPrevented || composing(e) || target.closest('button, [role="separator"]')) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
      e.preventDefault(); e.stopPropagation(); setFinding(current => current + 1); return;
    }
    if (!rows.length) return;
    const coord = target.closest<HTMLElement>("[data-cell]")?.dataset.cell;
    const [row, col] = coord?.split(":").map(Number) ?? [tabCell.row, tabCell.col];
    const cell = { row: row!, col: col! };
    const move = MOVES[e.key as keyof typeof MOVES];
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault(); e.stopPropagation(); setHasSelection(true);
      setSelection({ anchor: origin, end: { row: rows.length - 1, col: columns.length - 1 } });
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
      e.preventDefault();
      e.stopPropagation();
      void copyCells("tsv", !e.shiftKey);
    } else if (move && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      choose({ row: clamp(cell.row + move[0], 0, rows.length - 1), col: clamp(cell.col + move[1], 0, columns.length - 1) },
        e.shiftKey ? cell : undefined);
    } else if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      expand(cell);
    } else if (e.shiftKey && e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      selectRow(cell.row, cell.col);
    }
  }

  function resize(index: number, width: number) {
    const column = columns[index]!;
    setWidths(old => ({ ...old, [index]: { name: column.name, type: column.type_name, width: clamp(width, MIN_WIDTH, MAX_WIDTH) } }));
  }

  function startResize(e: PointerEvent<HTMLDivElement>, index: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.focus({ preventScroll: true });
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { pointer: e.pointerId, x: e.clientX, width: layout.sizes[index]! };
  }

  function endResize(e: PointerEvent<HTMLDivElement>) {
    if (drag.current?.pointer === e.pointerId) drag.current = undefined;
  }

  function endSelection(e: PointerEvent<HTMLDivElement>) {
    if (cellDrag.current?.pointer !== e.pointerId) return;
    cancelAnimationFrame(cellDrag.current.frame); cellDrag.current = undefined;
  }

  function moveSelection(e: PointerEvent<HTMLDivElement>) {
    const current = cellDrag.current;
    if (!current || current.pointer !== e.pointerId) return;
    current.x = e.clientX; current.y = e.clientY;
    const coord = (e.target as HTMLElement).closest<HTMLElement>("[data-cell]")?.dataset.cell;
    const [row, col] = coord?.split(":").map(Number) ?? [];
    const cell = coord ? { row: row!, col: col! } : undefined;
    // Capturing pointerdown retargets Chromium's click/dblclick away from the cell.
    if (!current.captured && (e.type === "pointerleave" || !cell || !sameCell(cell, current.start))) {
      e.currentTarget.setPointerCapture(e.pointerId); current.captured = true;
    }
    if (cell) setSelection({ anchor: current.anchor, end: cell });
    if (!current.frame) current.frame = requestAnimationFrame(dragSelection);
  }

  function dragSelection() {
    const current = cellDrag.current; const el = viewport.current;
    if (!current || !el) return;
    current.frame = 0;
    const rect = el.getBoundingClientRect();
    const dy = current.y < rect.top + headerHeight + 20 ? -ROW_HEIGHT : current.y > rect.bottom - 20 ? ROW_HEIGHT : 0;
    const dx = current.x < rect.left + ROW_NUMBER_WIDTH + 20 ? -28 : current.x > rect.right - 20 ? 28 : 0;
    if (dy || dx) { el.scrollTop += dy; el.scrollLeft += dx; readViewport(el); }
    const row = clamp(Math.floor((current.y - rect.top - headerHeight + el.scrollTop) / ROW_HEIGHT), 0, rows.length - 1);
    const col = clamp(columnEdge(layout.offsets, current.x - rect.left - ROW_NUMBER_WIDTH + el.scrollLeft, false) - 1, 0, columns.length - 1);
    setSelection({ anchor: current.anchor, end: { row, col } });
    if (dy || dx) current.frame = requestAnimationFrame(dragSelection);
  }

  async function copyCells(format: CopyFormat, headers = true) {
    const job = ++copyJob.current;
    const selected = hasSelection ? selection : null;
    const rowCount = selected ? bounds.bottom - bounds.top + 1 : rows.length;
    const cellCount = rowCount * (selected ? bounds.right - bounds.left + 1 : columns.length);
    const opts = { headers, table };
    let text: string;
    if (cellCount <= 50_000) text = copySelection(format, columns, rows, selected, opts);
    else {
      setCopying(true);
      const parts: string[] = [];
      const iterator = copySelectionParts(format, columns, rows, selected, opts);
      let done = false;
      while (!done) {
        await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
        if (copyJob.current !== job) return;
        const start = performance.now();
        for (let count = 0; count < 500; count++) {
          const part = iterator.next(); if (part.done) { done = true; break; }
          parts.push(part.value);
          if (performance.now() - start > 8) break;
        }
      }
      if (copyJob.current !== job) return;
      text = parts.join("");
    }
    setCopying(false);
    copy(text, t("db.grid.copiedRows", { n: rowCount }));
  }

  const menuItems: MenuItem[] = [
    { kind: "head", label: t("db.grid.copyAs") },
    ...(["tsv", "csv", "json", "markdown", "insert"] as const).map(format => ({ kind: "item" as const,
      label: t(`db.grid.copy${format === "tsv" ? "Tsv" : format === "csv" ? "Csv" : format === "json" ? "Json" : format === "markdown" ? "Markdown" : "Insert"}`), icon: "copy" as const,
      disabled: !rows.length || format === "insert" && !table,
      description: format === "insert" && !table ? t("db.grid.insertUnavailable") : undefined,
      onSelect: () => { void copyCells(format); },
    })),
    { kind: "sep" },
    { kind: "item", label: t("db.grid.send"), icon: "send", onSelect: () => setPicking(true) },
  ];

  function send(id: string, name: string) {
    const drafts = useUnsent.getState();
    const text = [drafts.bySession[id]?.text, sql ? sqlBlock(sql) : "", formatResult("markdown", columns, Array.from({ length: Math.min(50, rows.length) }, (_, i) => rows.row(i)))]
      .filter(Boolean).join("\n\n");
    drafts.set(id, { text });
    setPicking(false);
    flash(t("db.grid.sent", { name }), { kind: "success" });
  }

  const previewValue = expanded && expanded.row < rows.length ? rows.row(expanded.row)[expanded.col] : undefined;
  const rowCount = t("db.grid.rowCount", { n: rows.length }) + (hasMore ? ` · ${t("db.grid.more")}` : "");
  const spacer = colStart > 0
    ? <div aria-hidden="true" className="db-grid-col-spacer" style={{ width: layout.offsets[colStart] }} />
    : null;

  return (
    <div className="db-grid" onKeyDown={e => {
      if (copying && e.key === "Escape" && !composing(e)) {
        e.preventDefault(); e.stopPropagation(); copyJob.current++; setCopying(false);
      } else if (expanded && e.key === "Escape" && !composing(e)) {
        e.preventDefault();
        e.stopPropagation();
        closePreview();
      }
    }}>
      {finding > 0 && <GridFind query={findQuery} onChange={setFindQuery} index={findIndex} count={matches.length} searching={searching}
        loaded={rows.length} hasMore={hasMore} focusKey={finding} onMove={moveFind} onClose={closeFind} />}
      <div ref={viewport} className="db-grid-viewport" role="grid" aria-label={label} aria-multiselectable="true"
        aria-rowcount={rows.length + 1} aria-colcount={columns.length + 1} tabIndex={rows.length ? -1 : 0}
        onScroll={e => {
          const active = document.activeElement;
          const cell = active?.closest("[data-cell]");
          const el = e.currentTarget;
          pendingResizeFocus.current = active?.classList.contains("db-grid-resize") && el.contains(active) ? active : null;
          const coord = cell instanceof HTMLElement && el.contains(cell) ? cell.dataset.cell : undefined;
          if (coord) {
            const [row, col] = coord.split(":").map(Number);
            const y = row! * ROW_HEIGHT;
            const x = layout.offsets[col!]!;
            const outside = y + ROW_HEIGHT <= el.scrollTop || y >= el.scrollTop + el.clientHeight - headerHeight ||
              layout.offsets[col! + 1]! <= el.scrollLeft || x >= el.scrollLeft + el.clientWidth - ROW_NUMBER_WIDTH;
            if (outside) pendingFocus.current = true;
          }
          readViewport(el);
        }}
        onKeyDown={onGridKey} onContextMenu={e => {
          if ((e.target as HTMLElement).closest("input, textarea, [contenteditable=true]")) return;
          e.preventDefault();
          const cell = (e.target as HTMLElement).closest<HTMLElement>("[data-cell]");
          if (cell) { const [row, col] = cell.dataset.cell!.split(":").map(Number); if (!selected(row!, col!)) choose({ row: row!, col: col! }); }
          setMenu({ point: { x: e.clientX, y: e.clientY } });
        }} onPointerDown={e => {
          if (e.button !== 0) return;
          const coord = (e.target as HTMLElement).closest<HTMLElement>("[data-cell]")?.dataset.cell;
          if (!coord) return;
          const [row, col] = coord.split(":").map(Number); const cell = { row: row!, col: col! };
          choose(cell, e.shiftKey ? selection.anchor : undefined);
          cellDrag.current = { pointer: e.pointerId, anchor: e.shiftKey ? selection.anchor : cell, start: cell, captured: false, x: e.clientX, y: e.clientY, frame: 0 };
        }} onPointerMove={moveSelection} onPointerLeave={moveSelection}
        onPointerUp={endSelection} onPointerCancel={endSelection} onLostPointerCapture={endSelection}>
        <div className="db-grid-canvas" role="presentation" style={{
          width: layout.width, height: headerHeight + (rows.length + Number(Boolean(loadingMore))) * ROW_HEIGHT,
        }}>
          <div className={`db-grid-line db-grid-head${onQuickFilterApply ? " db-grid-head-filtered" : ""}`} role="row" aria-rowindex={1} style={{ height: headerHeight }}>
            <div className="db-grid-row-number" role="columnheader" aria-colindex={1} aria-label={t("db.grid.rowNumber")} style={{ width: ROW_NUMBER_WIDTH }}>
              <Tooltip content={t("db.grid.actions")}>
                <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("db.grid.actions")}
                  aria-haspopup="menu" aria-expanded={menu !== undefined} onClick={e => setMenu(menu && "anchor" in menu ? undefined : { anchor: e.currentTarget })}>
                  <Icon name="dots" size={14} />
                </button>
              </Tooltip>
            </div>
            {spacer}
            {columnIndices.map(col => {
              const column = columns[col]!;
              const width = layout.sizes[col]!;
              const direction = sort?.column === column.name ? sort.direction : undefined;
              const ariaSort = direction === "ASC" ? "ascending" : direction === "DESC" ? "descending" : undefined;
              const nameAndType = <>
                <span className="db-grid-clip">{column.name}</span>
                <span className="db-grid-clip db-grid-type">{column.type_name}</span>
              </>;
              return <div key={col} className="db-grid-column" role="columnheader" aria-colindex={col + 2} aria-sort={ariaSort} style={{ width }}>
                <Tooltip content={`${column.name} (${column.type_name})`} dismissOnEscape={!expanded}>
                  {/* The resize handle sits inside the trigger: keyboard focus on it shows the full name and type. */}
                  <span>
                    {onSort ? <button type="button" className="db-grid-sort" data-sort-column={column.name}
                      aria-label={t("db.grid.sort", { name: column.name })} aria-disabled={sortDisabled || undefined}
                      onClick={() => { if (!sortDisabled) onSort(column.name); }}>
                      <span className="db-grid-sort-label">{nameAndType}</span>
                      <span className="db-grid-sort-indicator">
                        {direction && <span role="img" aria-label={t(direction === "ASC" ? "db.grid.ascending" : "db.grid.descending")}>
                          <Icon name={direction === "ASC" ? "chevron-up" : "chevd"} size={12} />
                        </span>}
                      </span>
                    </button> : nameAndType}
                    <div className="db-grid-resize" role="separator" aria-orientation="vertical" tabIndex={0}
                      aria-label={t("db.grid.resize", { name: column.name })} aria-valuemin={MIN_WIDTH} aria-valuemax={MAX_WIDTH} aria-valuenow={width}
                      onKeyDown={e => {
                        if (e.defaultPrevented || composing(e) || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
                        e.preventDefault();
                        e.stopPropagation();
                        resize(col, width + (e.key === "ArrowRight" ? WIDTH_STEP : -WIDTH_STEP));
                      }}
                      onPointerDown={e => startResize(e, col)} onLostPointerCapture={endResize}
                      onPointerUp={endResize} onPointerCancel={endResize}
                      onPointerMove={e => {
                        const start = drag.current;
                        if (start && start.pointer === e.pointerId) resize(col, start.width + e.clientX - start.x);
                      }} />
                  </span>
                </Tooltip>
                {onQuickFilterApply && <input type="text" className="input input-compact db-grid-quick-filter" data-quick-column={column.name}
                  aria-label={t("db.grid.quickFilter", { name: column.name })} placeholder={t("db.grid.quickFilterHint")}
                  value={quickFilters && Object.hasOwn(quickFilters, column.name) ? quickFilters[column.name] : ""} readOnly={sortDisabled}
                  onChange={event => onQuickFilterChange?.(column.name, event.target.value)}
                  onKeyDown={event => {
                    if (event.defaultPrevented || composing(event) || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
                    if (event.key === "Enter" || event.key === "Escape") {
                      event.preventDefault(); event.stopPropagation();
                      if (!sortDisabled) onQuickFilterApply(column.name, event.key === "Escape", event.currentTarget);
                    }
                  }} />}
              </div>;
            })}
          </div>
          {Array.from({ length: rowEnd - rowStart }, (_, i) => {
            const row = rowStart + i;
            const values = rows.row(row);
            const rowSelected = hasSelection && row >= bounds.top && row <= bounds.bottom && bounds.left === 0 && bounds.right === columns.length - 1;
            return <div key={row} className="db-grid-line db-grid-row" role="row" aria-rowindex={row + 2}
              style={{ top: headerHeight + row * ROW_HEIGHT, height: ROW_HEIGHT }}>
              <div className="db-grid-row-number" role="rowheader" aria-colindex={1} aria-selected={rowSelected}
                aria-label={t("db.grid.selectRow", { n: row + 1 })} style={{ width: ROW_NUMBER_WIDTH }}
                onClick={() => selectRow(row, visibleCol)}>{row + 1}</div>
              {spacer}
              {columnIndices.map(col => {
                const cell = { row, col };
                const value = values[col] ?? null;
                const cellClass = value === null ? " db-grid-null" : "";
                const alignClass = NUMBERS.has(columns[col]!.type_name) ? " db-grid-number" : "";
                return <div key={col} role="gridcell" aria-colindex={col + 2} aria-selected={selected(row, col)} data-cell={`${row}:${col}`}
                  tabIndex={sameCell(cell, tabCell) ? 0 : -1} className={`db-grid-cell db-grid-clip${cellClass}${alignClass}${matchSet.has(row * columns.length + col) ? " db-grid-match" : ""}`}
                  style={{ width: layout.sizes[col] }}
                  onClick={e => choose(cell, e.shiftKey ? selection.end : undefined)}
                  onDoubleClick={() => expand(cell)}>{value ?? t("db.grid.null")}</div>;
              })}
            </div>;
          })}
          {loadingMore && <div className="db-grid-skeleton" role="status" aria-label={t("db.grid.loadingMore")}
            style={{ top: headerHeight + rows.length * ROW_HEIGHT, height: ROW_HEIGHT }} />}
        </div>
      </div>
      {expanded && <ValuePanel key={`${expanded.row}:${expanded.col}`} value={previewValue ?? null} onClose={closePreview} />}
      <div className="db-grid-footer">
        {copying ? <span role="status">{t("db.grid.copying")}</span> : <Tooltip content={rowCount} dismissOnEscape={!expanded}>
          <span className="db-grid-clip">{rowCount}</span>
        </Tooltip>}
      </div>
      {menu && <Menu {...menu} items={menuItems} label={t("db.grid.actions")} onClose={() => {
        setMenu(undefined);
        if ("point" in menu && document.activeElement?.closest('[role="menu"]')) focusCell(tabCell);
      }} />}
      {picking && <SessionPicker onClose={() => setPicking(false)} onPick={send} />}
    </div>
  );
}

function SessionPicker({ onClose, onPick }: { onClose(): void; onPick(id: string, name: string): void }) {
  const t = useT();
  const sessions = Object.values(useSessions(s => s.byId));
  return <Modal title={t("db.grid.pickSession")} size="list" closeLabel={t("common.close")} onClose={onClose}>
    {sessions.length === 0 ? <p>{t("db.grid.noSessions")}</p> : sessions.map(session =>
      <div key={session.id} className="db-grid-session">
        <Tooltip content={session.title} dismissOnEscape={false}>
          <button type="button" className="btn btn-ghost btn-sm" onClick={() => onPick(session.id, session.title)}>
            <span className="db-grid-clip">{session.title}</span>
          </button>
        </Tooltip>
      </div>)}
  </Modal>;
}
