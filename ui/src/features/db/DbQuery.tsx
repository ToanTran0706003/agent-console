import { useId, useLayoutEffect, useRef, useState, type ComponentProps, type ReactNode } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import type { DbCatalog } from "../../bindings/DbCatalog";
import type { DbExplain } from "../../bindings/DbExplain";
import type { DbRejection } from "../../bindings/DbRejection";
import type { DbUiRun as DbRun } from "./resultPaging";
import type { DbStatement } from "../../bindings/DbStatement";
import { formatDateTime, useT } from "../../i18n";
import { useDbWorkspace, useDbMemory } from "../../state/dbWorkspace";
import { useApi } from "../../ipc/context";
import { dbRejectKey, isDbError } from "../../ipc/dbError";
import { composing, useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { Modal } from "../../ui/Modal";
import { Tabs } from "../../ui/Tabs";
import { Tooltip } from "../../ui/Tooltip";
import { SqlEditor } from "./editor/SqlEditor";
import { ResultsGrid } from "./grid/ResultsGrid";
import { DbHistory } from "./DbHistory";
import { DbPlan } from "./DbPlan";
import { ExportDialog } from "./ExportDialog";
import { EnvironmentTag } from "./ConnectionList";
import { ProdWriteDialog } from "./ProdWriteDialog";
import { DbFailure } from "./requests";
import { appendDbPage, DbPageFailure, useDbPaging } from "./resultPaging";
import { AskAgentMenu } from "./ask/AskAgentMenu";
import { buildPlan, type PlanNode } from "./plan/planModel";
import type { Load } from "./requests";

type Mode = "statement" | "all" | "explain" | "analyze";
type Section = "results" | "notices" | "plan" | "history";
type Selection = { from: number; to: number; cursor: number };
type Request = { text: string; mode: Mode; selection: Selection };
type Execution = { request: Request; sql: string; offset: number; statements: DbStatement[]; explain: DbExplain | null };
type Outcome = { run: DbRun; execution: Execution; id: number };
const CANCELLED_BEFORE_RUN = Symbol();

function queryFor(request: Request, statements: DbStatement[]): Execution | undefined {
  const { text, mode, selection: { from, to, cursor } } = request;
  const explain = mode === "explain" || mode === "analyze" ? { analyze: mode === "analyze" } : null;
  if (mode === "all" && statements.length) return { request, sql: text, offset: 0, statements, explain };
  if (mode === "statement" && from !== to) {
    return statements.length ? { request, sql: text.slice(from, to), offset: from, statements, explain } : undefined;
  }
  // The lexer trims separators and trivia. A cursor in this space belongs to the previous statement.
  const next = statements.findIndex(part => part.from > cursor);
  const statement = next === -1 ? statements.at(-1) : statements[Math.max(0, next - 1)];
  if (statement) return {
    request, sql: text.slice(statement.from, statement.to), offset: statement.from,
    statements: [{ ...statement, from: 0, to: statement.to - statement.from }], explain,
  };
}

function affectedKinds(statements: DbStatement[]) {
  const counts = new Map<string, number>();
  for (const { kind, keyword } of statements) {
    if (kind !== "read") counts.set(keyword, (counts.get(keyword) ?? 0) + 1);
  }
  return [...counts];
}

export function DbQuery({ tabId, connection, database, label, active, blocked, completions, catalog, onCatalogRefresh, takeRunRequest }: {
  tabId: string; connection: DbConnection; database: string; label: string; active: boolean; blocked?: ReactNode;
  completions?: ComponentProps<typeof SqlEditor>["completions"];
  catalog?: Load<DbCatalog>;
  onCatalogRefresh?(): void;
  takeRunRequest?(id: string): boolean;
}) {
  const api = useApi();
  const t = useT();
  const id = useId();
  const tab = useDbWorkspace(state => state.workspace.tabs.find(item => item.id === tabId));
  const saved = tab?.kind === "query" ? tab : undefined;
  const patch = useDbWorkspace(state => state.patchTab);
  const sql = saved?.sql ?? "";
  const setSql = (sql: string) => patch(tabId, { sql });
  const text = useRef(sql);
  const selection = useRef<Selection | null>(null);
  const [errorRange, setErrorRange] = useState<{ from: number; to: number } | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [failed, setFailed] = useState<{ sql: string; plan?: PlanNode[] }>();
  const [cancelError, setCancelError] = useState<unknown>(null);
  const paging = useDbPaging(tabId);
  const [phase, setPhase] = useState<"split" | "run" | "cancel">();
  const [hasRun, setHasRun] = useState(false);
  const [confirm, setConfirm] = useState<{ execution: Execution; step: 1 | 2 }>();
  const [prod, setProd] = useState<Execution>();
  const [outcome, setOutcome] = useDbMemory<Outcome>(tabId);
  const [section, setSection] = useState<Section>("results");
  const [resultIndex, setResultIndex] = useState(0);
  const [menu, setMenu] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const cancelButton = useRef<HTMLButtonElement>(null);
  const editor = useRef<{ focus(): void }>(null);
  const operation = useRef<"split" | "confirm" | "run" | "cancel" | null>(null);
  const splitCancelled = useRef(false);
  const runNumber = useRef(0);
  const cancelRequest = useRef<Promise<null> | null>(null);
  const previous = useRef<Request | null>(null);
  const live = useRef(false);
  const unavailable = useRef(blocked);
  const visible = useRef(active);
  useLayoutEffect(() => { visible.current = active; }, [active]);
  const writeEnabled = useRef(connection.write_enabled);
  const workspace = useRef<HTMLDivElement>(null);
  const drag = useRef<{ y: number; size: number } | null>(null);
  const editorSize = saved?.editorSize ?? 40;
  const setEditorSize = (editorSize: number) => patch(tabId, { editorSize });
  useLayoutEffect(() => { unavailable.current = blocked; }, [blocked]);
  useLayoutEffect(() => { writeEnabled.current = connection.write_enabled; }, [connection.write_enabled]);
  useLayoutEffect(() => {
    live.current = true;
    return () => { live.current = false; };
  }, []);
  useLayoutEffect(() => {
    // Only the explicit SELECT 100 action supplies this transient, once-consumed request.
    if (active && !blocked && takeRunRequest?.(tabId)) void start(currentRequest("all"));
  }, [active, blocked, tabId, takeRunRequest]);
  useHotkey("ctrl+.", () => void cancel(), { enabled: active && (phase === "split" || phase === "run"), allowInInput: true });

  function change(value: string) {
    const normalized = value.replace(/\r\n?/g, "\n");
    text.current = normalized;
    setSql(normalized);
    setErrorRange(null);
  }

  function showError(problem: unknown, requestText: string, offset: number, keyword = "", durationMs = 0, failedSql = requestText) {
    setError(problem);
    setFailed({ sql: failedSql, plan: outcome?.execution.sql === failedSql && outcome.run.plan ? buildPlan(outcome.run.plan).roots : undefined });
    patch(tabId, { lastRun: { keyword, rows: null, durationMs, finishedAt: new Date().toISOString(), failed: true,
      sqlstate: isDbError(problem) ? problem.sqlstate ?? undefined : undefined } });
    if (!isDbError(problem) || text.current !== requestText) return;
    const rejection = problem.rejection as Partial<DbRejection> | null;
    if (problem.kind === "rejected" && typeof rejection?.from === "number" && typeof rejection.to === "number") {
      setErrorRange({ from: offset + rejection.from, to: offset + rejection.to });
    } else if (problem.position !== null && problem.position > 0) {
      const from = offset + problem.position - 1;
      setErrorRange({ from, to: from + 1 });
    }
  }

  function finishPhase() {
    if (active && cancelButton.current === document.activeElement) editor.current?.focus();
    setPhase(undefined);
  }

  async function execute(execution: Execution, prodConfirm?: string) {
    if (!live.current || (operation.current !== "split" && operation.current !== "confirm")) return;
    if (unavailable.current) {
      dismissConfirmation();
      return;
    }
    operation.current = "run";
    setPhase("run");
    setConfirm(undefined);
    setProd(undefined);
    setOutcome(undefined);
    paging.reset();
    setSection("results");
    const number = ++runNumber.current;
    const startedAt = performance.now();
    try {
      const run = await api.dbRun(tabId, connection.id, database, execution.sql, execution.explain, prodConfirm ?? null);
      if (!execution.explain && execution.statements.some(statement => ["CREATE", "ALTER", "DROP", "COMMENT", "RENAME"].includes(statement.keyword))) onCatalogRefresh?.();
      if (!live.current) return;
      setOutcome({ run, execution, id: number });
      patch(tabId, { lastRun: { keyword: run.results.at(-1)?.keyword ?? "EXPLAIN", rows: run.results.some(item => item.has_more || item.truncated) ? null : run.results.reduce((n, item) => n + (item.rows_affected ?? item.rows.length), 0), durationMs: run.duration_ms, finishedAt: new Date().toISOString(), failed: false } });
      setResultIndex(Math.max(0, run.results.length - 1));
      if (run.plan !== null) setSection("plan");
    } catch (problem) {
      if (live.current) {
        if (isDbError(problem) && problem.kind === "prod_confirm") {
          operation.current = "confirm";
          setProd(execution);
        } else showError(problem, execution.request.text, execution.offset,
          execution.explain ? "EXPLAIN" : execution.statements.at(-1)?.keyword ?? "", Math.round(performance.now() - startedAt), execution.sql);
      }
    } finally {
      // Finish the cancel IPC before another run can reuse this tab's client.
      await cancelRequest.current?.catch(() => {});
      if (operation.current !== "confirm") operation.current = null;
      if (live.current) {
        finishPhase();
        setCancelError(null);
      }
    }
  }

  function currentRequest(mode: Mode): Request {
    return { text: text.current, mode, selection: selection.current ?? { from: 0, to: 0, cursor: 0 } };
  }

  async function start(request: Request) {
    if (!visible.current || operation.current || paging.pending.current || unavailable.current || !request.text.trim()) return;
    setHasRun(true);
    operation.current = "split";
    splitCancelled.current = false;
    previous.current = request;
    setPhase("split");
    setError(null);
    setErrorRange(null);
    setCancelError(null);
    const selected = request.mode === "statement" && request.selection.from !== request.selection.to;
    try {
      const statements = await api.dbSplit(selected ? request.text.slice(request.selection.from, request.selection.to) : request.text);
      if (!live.current) return;
      const execution = queryFor(request, statements);
      if (splitCancelled.current || !execution || unavailable.current) return;
      const writes = affectedKinds(execution.statements).length > 0;
      // This view's copy of the connection can lag a save that just enabled writing, and the backend runs by the
      // saved setting: before a write would run unconfirmed, ask the saved list.
      const writable = writes && (writeEnabled.current
        || (await api.dbConnectionsList()).some(saved => saved.id === connection.id && saved.write_enabled));
      if (!live.current || splitCancelled.current || unavailable.current) return;
      if (writable) {
        operation.current = "confirm";
        setConfirm({ execution, step: 1 });
      } else {
        await execute(execution);
      }
    } catch (problem) {
      if (live.current && !splitCancelled.current) showError(problem, request.text, selected ? request.selection.from : 0, "", 0,
        selected ? request.text.slice(request.selection.from, request.selection.to) : request.text);
    } finally {
      if (operation.current === "split") operation.current = null;
      if (splitCancelled.current && live.current) setError(CANCELLED_BEFORE_RUN);
      if (live.current) finishPhase();
    }
  }

  function retry(request = previous.current) {
    if (request) void start(request.text === text.current ? request : currentRequest(request.mode));
  }

  async function cancel() {
    if (operation.current === "split") {
      // Keep this slot reserved until the pending split resolves.
      splitCancelled.current = true;
      setPhase("cancel");
      return;
    }
    if (operation.current !== "run") return;
    operation.current = "cancel";
    setPhase("cancel");
    setCancelError(null);
    const number = runNumber.current;
    try {
      const request = api.dbCancel(tabId);
      cancelRequest.current = request;
      await request;
    } catch (problem) {
      if (live.current && operation.current === "cancel" && number === runNumber.current) {
        operation.current = "run";
        setPhase("run");
        setCancelError(problem);
      }
    } finally {
      cancelRequest.current = null;
    }
  }

  async function loadMore() {
    if (!outcome || operation.current || blocked) return;
    await paging.fetchPage(page => setOutcome(current => current?.id === outcome.id
      ? { ...current, run: appendDbPage(current.run, page) } : current));
  }

  function dismissConfirmation() {
    operation.current = null;
    setConfirm(undefined);
    setProd(undefined);
  }

  const run = outcome?.run;
  const result = run?.results[resultIndex];
  const resultStatement = outcome?.execution.statements[result?.statement ?? resultIndex];
  const lastResult = !!run && resultIndex === run.results.length - 1;
  const rejection = isDbError(error) && error.kind === "rejected" ? error.rejection as Partial<DbRejection> | null : null;
  const cancelled = error === CANCELLED_BEFORE_RUN || (isDbError(error) && error.kind === "cancelled");
  const { error: fetchError, expired, fetching } = paging;
  const rows = run?.results.reduce((count, item) => count + (item.rows_affected ?? item.rows.length), 0) ?? 0;
  const rowLabel = t("db.query.rowCount", { rows });
  const durationLabel = t("db.query.duration", { ms: run?.duration_ms ?? 0 });
  const writable = run ? !run.read_only : connection.write_enabled;
  const target = `${connection.name} · ${database}`;
  const disabled = Boolean(phase || confirm || prod || blocked || fetching || !sql.trim());
  const summary = (item: DbRun["results"][number]) => t("db.query.resultOption", {
    index: item.statement + 1, keyword: item.keyword, rows: item.rows_affected ?? item.rows.length,
  });
  const resize = (value: number) => setEditorSize(Math.min(75, Math.max(20, Math.round(value))));
  const restored = !outcome && !hasRun && !phase && saved?.lastRun;

  return <div className="db-query">
    {blocked}
    {restored && <div className="db-query-toolbar" role="status">
      <span>{t(restored.failed ? "db.workspace.lastFailed" : restored.rows === null ? "db.workspace.lastRunUnknownRows" : "db.workspace.lastRun", {
        rows: restored.rows ?? 0, ms: restored.durationMs, at: formatDateTime(restored.finishedAt), state: restored.sqlstate ? ` · ${restored.sqlstate}` : "",
      })}</span>
      <button type="button" className="btn btn-outline btn-sm" disabled={!active || Boolean(blocked || phase)} onClick={() => void start(currentRequest("all"))}>{t("db.workspace.rerun")}</button>
    </div>}
    <div className="db-query-toolbar db-query-controls">
      <button type="button" className="btn btn-sm" onClick={() => void start(currentRequest("statement"))} disabled={disabled} aria-keyshortcuts="Control+Enter">
        <Icon name="play" size={14} />{t("db.query.run")}
      </button>
      <button type="button" className="btn btn-outline btn-sm" onClick={() => void start(currentRequest("all"))} disabled={disabled} aria-keyshortcuts="Control+Shift+Enter">
        {t("db.query.runAll")}
      </button>
      <button type="button" className="btn btn-ghost btn-sm" ref={anchor} aria-haspopup="menu" aria-expanded={menu}
        onClick={() => setMenu(!menu)} disabled={disabled}>
        {t("db.query.explain")}<Icon name="chevd" size={12} />
      </button>
      {active && menu && <Menu anchor={anchor.current ?? undefined} label={t("db.query.explain")} onClose={() => setMenu(false)} items={[
        { kind: "item", label: t("db.query.explain"), onSelect: () => void start(currentRequest("explain")) },
        { kind: "item", label: t("db.query.analyze"), onSelect: () => void start(currentRequest("analyze")) },
      ]} />}
      {active && <AskAgentMenu connection={connection} database={database} sql={sql} errorSql={failed?.sql} plan={failed?.plan}
        catalog={catalog} onCatalogRefresh={onCatalogRefresh} disabled={Boolean(phase || confirm || blocked)}
        error={isDbError(error) && error.kind !== "cancelled" ? { message: error.message, sqlstate: error.sqlstate ?? undefined,
          position: error.position ?? undefined, hint: error.hint ?? undefined } : undefined} />}
      <div className="db-query-activity" inert={!phase} aria-hidden={!phase}>
        <span role="status" className="db-query-running"><span className="db-query-spinner" aria-hidden="true" />{t("db.query.running")}</span>
        <button ref={cancelButton} type="button" className="btn btn-outline btn-sm" aria-disabled={phase === "cancel"}
          onClick={() => { if (phase && phase !== "cancel") void cancel(); }} aria-keyshortcuts="Control+.">
          <Icon name="stop" size={14} />{t("db.query.cancel")}
        </button>
      </div>
      <Tooltip content={target}><span className="db-query-target db-muted db-ellipsis">{target}</span></Tooltip>
      <EnvironmentTag environment={connection.environment} />
    </div>
    <div className="db-query-split" ref={workspace}>
      <div className="db-query-editor" style={{ flexBasis: `${editorSize}%` }}>
        <SqlEditor value={sql} label={t("db.query.editor")} onChange={change} selectionRef={selection} completions={completions}
          focusRef={editor} errorRange={errorRange} onRun={mode => void start(currentRequest(mode))} onCancel={() => void cancel()} />
      </div>
      <div className="db-query-divider" role="separator" tabIndex={0} aria-label={t("db.query.split")}
        aria-orientation="horizontal" aria-valuemin={20} aria-valuemax={75} aria-valuenow={editorSize}
        onKeyDown={event => {
          if (composing(event) || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
          event.preventDefault();
          resize(editorSize + (event.key === "ArrowDown" ? 5 : -5));
        }}
        onPointerDown={event => {
          if (event.button !== 0 || drag.current) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          drag.current = { y: event.clientY, size: editorSize };
        }}
        onPointerMove={event => {
          const height = workspace.current?.clientHeight;
          if (drag.current && height) resize(drag.current.size + 100 * (event.clientY - drag.current.y) / height);
        }}
        onLostPointerCapture={() => { drag.current = null; }} />
      {rejection ? <p className="db-query-warning" role="alert"><Icon name="alert" size={14} />
        {t(dbRejectKey(rejection.reason ?? ""), { token: rejection.token ?? "" })}</p>
        : cancelled ? <p className="db-query-message db-muted" role="status">{t("db.query.cancelled")}</p>
          : error !== null && <DbFailure error={error} retry={() => retry()} />}
      {cancelError !== null && <DbFailure error={cancelError} retry={() => void cancel()} />}
      <div className="db-subtabs db-query-subtabs">
        <Tabs<Section> label={t("db.tabSections", { name: label })} value={section} onChange={setSection} controls={id} items={[
          { value: "results", label: <>{t("db.query.results")} <TabCount n={run?.results.length ?? 0} /></> },
          { value: "notices", label: <>{t("db.query.notices")} <TabCount n={run?.notices.length ?? 0} /></> },
          { value: "plan", label: t("db.query.explain") },
          { value: "history", label: t("db.query.history") },
        ]} />
        {section === "results" && <ExportDialog tabId={tabId} connectionId={connection.id} database={database}
          sql={result && resultStatement ? outcome!.execution.sql.slice(resultStatement.from, resultStatement.to) : ""}
          disabled={Boolean(phase || confirm || blocked || fetching)} />}
      </div>
      <div id={id} role="tabpanel" aria-label={t("db.query.section", { name: label })} className="db-query-content">
        {section === "results" && (!result || !outcome
          ? <p className="db-query-message db-muted">{t(restored ? "db.workspace.resultsNotKept" : outcome || phase ? "db.empty" : "db.query.emptyResults")}</p>
          : <>
            {outcome.run.results.length > 1 && <div className="db-query-toolbar">
              <span className="select-wrap"><select className="select select-compact db-ellipsis" aria-label={t("db.query.pickResult")} value={resultIndex}
                onChange={event => setResultIndex(Number(event.target.value))}>
                {outcome.run.results.map((item, index) => <option key={index} value={index}>{summary(item)}</option>)}
              </select></span>
            </div>}
            {lastResult && fetchError !== null && <DbPageFailure error={fetchError} expired={expired} disabled={Boolean(phase || blocked)}
              retry={() => void loadMore()} rerun={() => void start(outcome.execution.request)} />}
            {result.columns.length ? <ResultsGrid key={`${tabId}-${outcome.id}-${resultIndex}`}
              columns={result.columns} rows={result.rows} hasMore={lastResult && result.has_more && !expired}
              loadingMore={lastResult && fetching}
              onLoadMore={lastResult && !phase && !confirm && !blocked && !fetching && fetchError === null ? () => void loadMore() : undefined}
              sql={outcome.execution.sql.slice(resultStatement?.from ?? 0, resultStatement?.to)} label={summary(result)} />
              : <p className="db-query-message">{result.rows_affected === null ? t("db.query.done") : t("db.query.affected", {
                keyword: result.keyword, rows: result.rows_affected,
              })}</p>}
            {result.truncated && <p className="db-query-message db-muted">{t("db.query.truncated")}</p>}
          </>)}
        {section === "notices" && (run?.notices.length ? <ul className="db-query-notices">
          {run.notices.map((notice, index) => <li key={index}>
            <strong>{notice.severity}</strong> {notice.message}
            {notice.detail && <div>{notice.detail}</div>}
            {notice.hint && <div>{notice.hint}</div>}
          </li>)}
        </ul> : <p className="db-query-message db-muted">{t("db.empty")}</p>)}
        {section === "plan" && <DbPlan plan={run?.plan ?? null} />}
        {section === "history" && <DbHistory connectionId={connection.id} onRestore={change} />}
      </div>
    </div>
    <div className="db-query-status">
      <EnvironmentTag environment={connection.environment} />
      {run && <><Tooltip content={rowLabel}><span className="db-ellipsis">{rowLabel}</span></Tooltip><span>·</span>
      <Tooltip content={durationLabel}><span className="db-ellipsis">{durationLabel}</span></Tooltip><span>·</span></>}
      <span className={writable ? "db-mode-write" : undefined}>{writable && <Icon name="alert" size={12} />}
        {t(writable ? "db.write" : "db.readonly")}
      </span>
    </div>
    {active && confirm && <Modal role="alertdialog" size="confirm" title={t(confirm.step === 1 ? "db.query.writeTitle" : "db.query.confirmTitle")}
      description={t(confirm.execution.explain?.analyze ? "db.query.analyzeWarning" : "db.query.writeWarning")}
      onClose={dismissConfirmation} footer={<>
        <button className="btn btn-outline" type="button" onClick={dismissConfirmation}>{t("db.query.cancel")}</button>
        <button className="btn btn-destructive" type="button" onClick={() => {
          if (confirm.step === 1) setConfirm({ ...confirm, step: 2 });
          else if (connection.environment === "prod") { setProd(confirm.execution); setConfirm(undefined); }
          else void execute(confirm.execution);
        }}>{t(confirm.step === 1 ? "db.query.continue" : "db.query.confirm")}</button>
      </>}>
      <p className="db-query-warning"><Icon name="alert" size={16} />
        {affectedKinds(confirm.execution.statements).map(([keyword, count]) => t("db.query.kindCount", { keyword, count })).join(", ")}
      </p>
      <p className="db-query-message"><EnvironmentTag environment={connection.environment} /> {connection.name} · {database}</p>
    </Modal>}
    {active && prod && <ProdWriteDialog key={prod.sql} connection={connection} database={database} kinds={affectedKinds(prod.statements)}
      onClose={dismissConfirmation} onConfirm={name => void execute(prod, name)} />}
  </div>;
}

/** A tab count in a fixed-width slot, so 9 -> 10 does not move the tabs after it (C1). */
function TabCount({ n }: { n: number }) {
  return <span className="db-query-count">({n > 99 ? "99+" : n})</span>;
}
