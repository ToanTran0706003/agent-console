import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { DbUiRun as DbRun } from "./resultPaging";
import { useDbWorkspace, useDbMemory } from "../../state/dbWorkspace";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { composing } from "../../ui/hotkeys";
import type { ObjectLocation } from "./catalog";
import { ResultsGrid, type GridSort } from "./grid/ResultsGrid";
import { DbFailure, DbLoading } from "./requests";
import { ExportDialog } from "./ExportDialog";
import { appendDbPage, DbPageFailure, useDbPaging } from "./resultPaging";

type Request = { filter: string; sort?: GridSort; quick?: Record<string, string> };
type Outcome = { run: DbRun; sql: string; request: Request; id: number };

function quoteIdentifier(name: string) {
  return '"' + name.replaceAll('"', '""') + '"';
}

function quoteLiteral(value: string) { return "'" + value.replaceAll("'", "''") + "'"; }

export function DbData({ tabId, connectionId, location, label, active, blocked, closing }: {
  tabId: string; connectionId: string; location: ObjectLocation; label: string; active: boolean; blocked?: ReactNode;
  closing?: Promise<void>;
}) {
  const api = useApi();
  const t = useT();
  const filterErrorId = useId();
  const paging = useDbPaging(tabId);
  const objectId = tabId.startsWith("data:") ? tabId.slice(5) : tabId;
  const saved = useDbWorkspace(state => state.workspace.tabs.find(tab => tab.id === objectId));
  const patch = useDbWorkspace(state => state.patchTab);
  const initialRequest = useRef<Request>({ filter: saved?.kind === "object" ? saved.dataFilter ?? "" : "", sort: saved?.kind === "object" && saved.dataSort ? { column: saved.dataSort.column, direction: saved.dataSort.desc ? "DESC" : "ASC" } : undefined });
  const [draft, setDraft] = useState(initialRequest.current.filter);
  const [outcome, setOutcome] = useDbMemory<Outcome>(tabId);
  const [quickDraft, setQuickDraft] = useState<Record<string, string>>(() => outcome?.request.quick ?? {});
  const [busy, setBusy] = useState(false);
  const [invalid, setInvalid] = useState(false);
  const [failure, setFailure] = useState<{ problem: unknown; request: Request }>();
  const live = useRef(false);
  const unavailable = useRef(blocked);
  const running = useRef(false);
  const started = useRef(false);
  const runNumber = useRef(0);
  const region = useRef<HTMLDivElement>(null);
  const restoreSort = useRef<string>(undefined);
  const restoreQuick = useRef<string>(undefined);
  const { database, schema, object: { name } } = location;
  const resetPaging = paging.reset;
  const pendingPage = paging.pending;

  useLayoutEffect(() => {
    live.current = true;
    return () => { live.current = false; };
  }, []);
  useLayoutEffect(() => { unavailable.current = blocked; }, [blocked]);
  useLayoutEffect(() => {
    const column = restoreSort.current;
    const quick = restoreQuick.current;
    restoreSort.current = undefined;
    restoreQuick.current = undefined;
    if (!active || column === undefined && quick === undefined || document.activeElement !== document.body) return;
    const headers = region.current?.querySelectorAll<HTMLButtonElement>("[data-sort-column]");
    if (quick !== undefined) return; // The new grid reveals and focuses its virtualized filter input.
    // ponytail: a sorted column scrolled out of the new grid's window is not rendered; focus the grid instead of the page.
    const target = Array.from(headers ?? []).find(button => button.dataset.sortColumn === column)
      ?? region.current?.querySelector<HTMLElement>('[role="grid"]');
    target?.focus({ preventScroll: true });
  }, [outcome?.id, active]);

  const run = useCallback(async (request: Request, sortButton?: HTMLElement) => {
    if (!live.current || unavailable.current || running.current || pendingPage.current) return;
    const wasStarted = started.current;
    running.current = true;
    started.current = true;
    setBusy(true);
    setInvalid(false);
    setFailure(undefined);
    const { filter, sort } = request;
    patch(objectId, { dataFilter: filter, dataSort: sort ? { column: sort.column, desc: sort.direction === "DESC" } : undefined });
    let sql = `SELECT * FROM ${quoteIdentifier(schema)}.${quoteIdentifier(name)}`;
    const quick = Object.entries(request.quick ?? {}).filter(([, value]) => value !== "").map(([column, value]) => {
      const escaped = value.replaceAll("\\", "\\\\").replaceAll("%", "\\%").replaceAll("_", "\\_");
      return `${quoteIdentifier(column)}::text ILIKE ${quoteLiteral(`%${escaped}%`)} ESCAPE '\\'`;
    });
    if (quick.length) sql += ` WHERE ${filter ? `(${filter}\n) AND ` : ""}${quick.join(" AND ")}`;
    else if (filter) sql += ` WHERE ${filter}`;
    // On its own line: a line comment ending the filter must not swallow the ORDER BY.
    if (sort) sql += `\nORDER BY ${quoteIdentifier(sort.column)} ${sort.direction}`;
    try {
      if (closing) await closing;
      if (!live.current || unavailable.current) {
        started.current = wasStarted;
        return;
      }
      const parts = await api.dbSplit(sql);
      if (!live.current || unavailable.current) {
        started.current = wasStarted;
        return;
      }
      if (parts.length !== 1 || parts[0]?.kind !== "read") {
        setInvalid(true);
        return;
      }
      resetPaging();
      const result = await api.dbRun(tabId, connectionId, database, sql, null);
      if (!live.current) return;
      if (sortButton && document.activeElement === sortButton) {
        restoreSort.current = sortButton.dataset.sortColumn;
        restoreQuick.current = sortButton.dataset.quickColumn;
      }
      setOutcome({ run: result, sql, request, id: ++runNumber.current });
    } catch (problem) {
      if (live.current) {
        resetPaging();
        setOutcome(undefined);
        setFailure({ problem, request });
      }
    } finally {
      running.current = false;
      if (live.current) setBusy(false);
    }
  }, [api, closing, connectionId, database, name, pendingPage, resetPaging, schema, tabId, patch, objectId]);

  useEffect(() => {
    if (!active || blocked || started.current) return;
    let live = true;
    queueMicrotask(() => { if (live) void run(initialRequest.current); });
    return () => { live = false; };
  }, [active, blocked, busy, run]);

  const result = outcome?.run.results.at(-1);
  const request = outcome?.request ?? failure?.request ?? { filter: "" };
  const disabled = Boolean(blocked) || busy || paging.fetching;
  function loadMore() {
    if (!active || blocked || running.current || !outcome) return;
    void paging.fetchPage(page => setOutcome(current => current?.id === outcome.id
      ? { ...current, run: appendDbPage(current.run, page) } : current));
  }

  function sortColumn(column: string) {
    const current = request.sort?.column === column ? request.sort.direction : undefined;
    const sort: GridSort | undefined = current === "DESC" ? undefined : { column, direction: current === "ASC" ? "DESC" : "ASC" };
    const focused = document.activeElement;
    void run({ ...request, sort }, focused instanceof HTMLElement && focused.dataset.sortColumn === column ? focused : undefined);
  }

  function quickFilter(column: string, clear: boolean, input: HTMLInputElement) {
    const quick = { ...quickDraft };
    if (clear) delete quick[column];
    setQuickDraft(quick);
    void run({ ...request, filter: draft.trim(), quick }, input);
  }

  return <div className="db-query-content" ref={region} aria-busy={busy}>
    {active && blocked}
    <div className="db-query-toolbar">
      <input className="input input-compact db-data-filter" type="text" aria-label={t("db.data.filter")}
        placeholder={t("db.data.filter")} aria-invalid={invalid || undefined} value={draft} readOnly={disabled}
        aria-describedby={invalid ? filterErrorId : undefined}
        onChange={event => { setDraft(event.target.value); setInvalid(false); }}
        onKeyDown={event => {
          if (event.defaultPrevented || composing(event) || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey
            || (event.key !== "Enter" && event.key !== "Escape")) return;
          event.preventDefault();
          event.stopPropagation();
          if (disabled) return;
          const filter = event.key === "Escape" ? "" : draft.trim();
          if (event.key === "Escape") setDraft("");
          void run({ ...request, filter });
        }} />
      <ExportDialog tabId={tabId} connectionId={connectionId} database={database} sql={outcome?.sql ?? ""} disabled={disabled} />
    </div>
    {invalid && <p id={filterErrorId} className="db-query-message db-query-warning" role="alert">{t("db.data.invalidFilter")}</p>}
    {!blocked && busy && !outcome && <DbLoading region="tab" />}
    {!blocked && failure && <DbFailure error={failure.problem} retry={() => void run(failure.request)} />}
    {outcome && result && <>
      {paging.error !== null && <DbPageFailure error={paging.error} expired={paging.expired} disabled={disabled}
        retry={loadMore} rerun={() => void run(outcome.request)} />}
      <ResultsGrid key={outcome.id} columns={result.columns} rows={result.rows}
        table={`${quoteIdentifier(location.schema)}.${quoteIdentifier(location.object.name)}`}
        quickFilters={quickDraft} onQuickFilterChange={(column, value) => setQuickDraft(current => ({ ...current, [column]: value }))}
        initialQuickFocus={restoreQuick.current}
        onQuickFilterApply={quickFilter}
        hasMore={result.has_more && !paging.expired} loadingMore={paging.fetching}
        onLoadMore={active && !disabled && paging.error === null ? loadMore : undefined}
        sort={outcome.request.sort} onSort={sortColumn} sortDisabled={disabled} sql={outcome.sql} label={label} />
      {result.truncated && <p className="db-query-message db-muted">{t("db.query.truncated")}</p>}
    </>}
  </div>;
}
