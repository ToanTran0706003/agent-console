import "../../i18n/db";
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type JSX, type KeyboardEvent } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import type { DbCatalog } from "../../bindings/DbCatalog";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { ConnectionDialog } from "./ConnectionDialog";
import { ConnectionList, EnvironmentTag } from "./ConnectionList";
import { DbQuery } from "./DbQuery";
import { DbTable } from "./DbTable";
import { DbTree, TreeTitle } from "./DbTree";
import { dataTabId, hasStructure, objectKey, objectLabel, useDbCatalog, type ObjectLocation, type QueryCatalog } from "./catalog";
import { DbFailure, DbLoading, DbReconnect, useDbRequest, type Load } from "./requests";
import "./db.css";
import { flushDbWorkspace, useDbWorkspace, type DbTabState } from "../../state/dbWorkspace";

type Tab = DbTabState;
type TabsState = { all: Tab[]; active: string | null };
type DialogTarget = { connection: DbConnection | null; startWithUri?: boolean };

function cursorTabId(tab: Tab) {
  if (!("location" in tab)) return tab.id;
  if (hasStructure(tab.location.object.kind)) return dataTabId(tab.id);
}

const MIN_WIDTH = 240;
const MAX_WIDTH = 360;
const clamp = (width: number) => Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.round(width)));
function withoutTabs(state: TabsState, remove: (tab: Tab) => boolean): TabsState {
  const index = state.all.findIndex(tab => tab.id === state.active);
  const all = state.all.filter(tab => !remove(tab));
  return { all, active: all.some(tab => tab.id === state.active) ? state.active : all[Math.min(index, all.length - 1)]?.id ?? null };
}

export default function DbView({ visible = true }: { visible?: boolean }) {
  const api = useApi();
  const t = useT();
  const workspace = useDbWorkspace(state => state.workspace);
  const initialized = useDbWorkspace(state => state.initialized);
  const dropped = useDbWorkspace(state => state.dropped);
  const trimmed = useDbWorkspace(state => state.trimmed);
  const update = useDbWorkspace(state => state.update);
  const width = workspace.panelWidth;
  const setWidth = (panelWidth: number) => update(w => ({ ...w, panelWidth }));
  const requestedId = workspace.currentConnectionId;
  const setRequestedId = (id?: string) => update(w => ({ ...w, currentConnectionId: id ?? null }));
  const [disconnectedIds, setDisconnectedIds] = useState(new Set<string>());
  const [disconnect, setDisconnect] = useState<{ id: string; pending: true } | { id: string; pending: false; error: unknown }>();
  const filterInput = useRef<HTMLInputElement>(null);
  const tree = useRef<HTMLDivElement>(null);
  const [dialog, setDialog] = useState<DialogTarget>();
  const [filter, setFilter] = useState("");
  const tabs: TabsState = { all: workspace.tabs, active: workspace.activeTabId };
  function setTabs(change: TabsState | ((state: TabsState) => TabsState)) {
    update(w => {
      const next = typeof change === "function" ? change({ all: w.tabs, active: w.activeTabId }) : change;
      return { ...w, tabs: next.all, activeTabId: next.active };
    });
  }
  const selectedDatabase = requestedId && workspace.selectedDatabase[requestedId] ? { connectionId: requestedId, name: workspace.selectedDatabase[requestedId]! } : undefined;
  function setSelectedDatabase(value?: { connectionId: string; name: string }) {
    if (value) update(w => ({ ...w, selectedDatabase: { ...w.selectedDatabase, [value.connectionId]: value.name } }));
  }
  const { entries: catalogs, read: readCatalog, discard: discardCatalog } = useDbCatalog();
  const catalog = useMemo(() => Object.fromEntries(Object.entries(catalogs).flatMap(([key, entry]) => entry.status !== "ready" ? [] : [[key, {
    schemas: entry.data.schemas.map(schema => schema.name),
    tables: entry.data.schemas.flatMap(schema => schema.relations.map(relation => ({ schema: schema.name, name: relation.name, columns: relation.columns }))),
    functions: entry.data.schemas.flatMap(schema => schema.functions.map(name => ({ schema: schema.name, name }))),
  }]])), [catalogs]);
  const [closeError, setCloseError] = useState<{ id: string; error: unknown }>();
  const nextQuery = useRef(1);
  const runRequests = useRef(new Set<string>());
  const takeRunRequest = useCallback((id: string) => runRequests.current.delete(id), []);
  const openCursors = useRef(new Set<string>());
  const closingCursors = useRef(new Map<string, Promise<void>>());
  const mounted = useRef(false);
  const load = useCallback(() => api.dbConnectionsList(), [api]);
  const list = useDbRequest(load);
  const latestList = useRef<DbConnection[]>([]);
  const [savedConnections, setSavedConnections] = useState<{ base: DbConnection[]; data: DbConnection[] }>();

  useLayoutEffect(() => {
    if (list.state.status === "ready") {
      latestList.current = list.state.data;
      useDbWorkspace.getState().initialize(list.state.data);
      for (const tab of useDbWorkspace.getState().workspace.tabs) {
        const id = cursorTabId(tab); if (id) openCursors.current.add(id);
      }
    }
  }, [list.state]);

  useEffect(() => {
    mounted.current = true;
    const cursors = openCursors.current;
    const closing = closingCursors.current;
    return () => {
      mounted.current = false;
      queueMicrotask(() => {
        if (mounted.current) return;
        for (const id of cursors) if (!closing.has(id)) void api.dbCloseTab(id).catch(() => {});
        cursors.clear();
      });
    };
  }, [api]);

  useEffect(() => {
    if (!initialized || list.state.status !== "ready") return;
    const connections = savedConnections?.base === list.state.data ? savedConnections.data : list.state.data;
    for (const tab of workspace.tabs) if (connections.some(connection => connection.id === tab.connectionId) && !disconnectedIds.has(tab.connectionId)) {
      readCatalog(tab.connectionId, tab.kind === "query" ? tab.database : tab.location.database);
    }
    const connection = connections.find(item => item.id === requestedId) ?? connections[0];
    if (connection && !disconnectedIds.has(connection.id)) {
      const database = workspace.selectedDatabase[connection.id] ?? (filter.trim() ? connection.database : undefined);
      if (database) readCatalog(connection.id, database);
    }
  }, [initialized, list.state, savedConnections, workspace.tabs, workspace.selectedDatabase, requestedId, disconnectedIds, filter, readCatalog]);
  useEffect(() => {
    // shortcut: native quit may skip beforeunload, losing <500 ms of typing; upgrade by flushing on a Rust quit event.
    window.addEventListener("beforeunload", flushDbWorkspace);
    return () => { flushDbWorkspace(); window.removeEventListener("beforeunload", flushDbWorkspace); };
  }, []);
  if (list.state.status === "loading" || (list.state.status === "ready" && !initialized)) return <DbLoading region="view" />;
  if (list.state.status === "error") return <DbFailure error={list.state.error} retry={list.retry} page />;
  const listed = list.state.data;
  const connections = savedConnections?.base === listed ? savedConnections.data : listed;
  const current = connections.find(connection => connection.id === requestedId) ?? connections[0];
  const disconnected = Boolean(current && disconnectedIds.has(current.id));

  function reconnect(id: string) {
    if (!disconnectedIds.has(id)) return;
    setDisconnectedIds(ids => {
      const next = new Set(ids);
      next.delete(id);
      return next;
    });
  }

  function reconnectNotice(id: string) {
    const pending = disconnect?.id === id && disconnect.pending;
    if (pending || disconnectedIds.has(id)) return <DbReconnect pending={pending} onConnect={() => reconnect(id)} />;
  }

  function select(id: string) {
    if (id !== current?.id || disconnected) {
      setFilter("");
    }
    setRequestedId(id);
    reconnect(id);
    setDisconnect(undefined);
  }

  async function disconnectCurrent(id: string, propagateError = false) {
    if (disconnect?.pending) return;
    setDisconnect({ id, pending: true });
    try {
      await api.dbDisconnect(id);
      setDisconnectedIds(ids => new Set(ids).add(id));
      setFilter("");
      setDisconnect(undefined);
    } catch (error) {
      if (propagateError) { setDisconnect(undefined); throw error; }
      setDisconnect({ id, pending: false, error });
    }
  }

  function openObject(location: ObjectLocation, connectionId: string, pin = false) {
    const id = objectKey(location, connectionId);
    const existing = tabs.all.find(tab => tab.id === id);
    if (!existing) for (const tab of tabs.all) if (tab.kind === "object" && tab.preview) closeTab(tab);
    if (hasStructure(location.object.kind)) {
      const cursor = dataTabId(id);
      openCursors.current.add(cursor);
      if (closeError?.id === cursor) setCloseError(undefined);
    }
    setTabs(state => ({
      active: id,
      all: existing ? state.all.map(tab => tab.id === id && tab.kind === "object" && pin ? { ...tab, preview: false } : tab)
        : [...state.all.filter(tab => tab.kind !== "object" || !tab.preview), { kind: "object", id, connectionId, location, mode: "structure", preview: !pin }],
    }));
    update(w => ({ ...w, recent: { ...w.recent, [connectionId]: [location,
      ...(w.recent[connectionId] ?? []).filter(item => objectKey(item, connectionId) !== id)].slice(0, 10) } }));
  }

  function openQuery(connection: DbConnection, target?: { database: string; schema: string; sql?: string; run?: boolean }) {
    const id = crypto.randomUUID();
    const database = target?.database ?? (selectedDatabase?.connectionId === connection.id ? selectedDatabase.name : connection.database);
    readCatalog(connection.id, database);
    const number = Math.max(nextQuery.current++, ...tabs.all.map(tab => tab.kind === "query" ? tab.number + 1 : 1));
    openCursors.current.add(id);
    if (target?.run) runRequests.current.add(id);
    setTabs(state => ({ active: id, all: [...state.all, { kind: "query", id, connectionId: connection.id, database, number, sql: target?.sql ?? "", defaultSchema: target?.schema }] }));
  }

  function closeCursor(id: string) {
    openCursors.current.delete(id);
    if (closingCursors.current.has(id)) return;
    setCloseError(undefined);
    const closing = api.dbCloseTab(id).then(() => {}, error => {
      if (mounted.current && !openCursors.current.has(id)) {
        openCursors.current.add(id);
        setCloseError({ id, error });
      }
    }).finally(() => closingCursors.current.delete(id));
    closingCursors.current.set(id, closing);
  }

  function closeTab(tab: Tab) {
    runRequests.current.delete(tab.id);
    useDbWorkspace.setState(state => ({ memory: Object.fromEntries(Object.entries(state.memory).filter(([id]) => id !== tab.id && id !== dataTabId(tab.id))) }));
    const id = cursorTabId(tab);
    if (id !== undefined) closeCursor(id);
  }

  function closeConnectionTabs(connectionId: string) {
    for (const tab of tabs.all) {
      if (tab.connectionId === connectionId) closeTab(tab);
    }
    setTabs(state => withoutTabs(state, tab => tab.connectionId === connectionId));
    discardCatalog(connectionId);
  }

  function saved(connection: DbConnection) {
    const base = latestList.current;
    setSavedConnections(previous => {
      const data = previous?.base === base ? previous.data : base;
      return { base, data: data.some(item => item.id === connection.id)
        ? data.map(item => item.id === connection.id ? connection : item) : [...data, connection] };
    });
    const previous = dialog?.connection;
    if (previous && (previous.host !== connection.host || previous.port !== connection.port ||
      previous.database !== connection.database || previous.username !== connection.username)) {
      closeConnectionTabs(connection.id);
      update(w => ({ ...w, selectedDatabase: Object.fromEntries(Object.entries(w.selectedDatabase).filter(([id]) => id !== connection.id)) }));
      setFilter("");
    }
    setRequestedId(connection.id); setDisconnect(undefined);
    if (connection.id !== current?.id) setFilter("");
    list.retry({ keepReady: true });
  }

  function deleted(id: string) {
    setDialog(undefined);
    const data = connections.filter(connection => connection.id !== id);
    setSavedConnections({ base: latestList.current, data });
    if (id === current?.id) { setRequestedId(data[0]?.id); setDisconnect(undefined); setFilter(""); }
    reconnect(id);
    update(w => ({ ...w, selectedDatabase: Object.fromEntries(Object.entries(w.selectedDatabase).filter(([key]) => key !== id)) }));
    closeConnectionTabs(id);
    list.retry({ keepReady: true });
  }

  const connectionList = <ConnectionList connections={connections} currentId={current?.id} visible={visible} disconnectedIds={disconnectedIds}
    onSelect={select} onAdd={startWithUri => setDialog({ connection: null, startWithUri })} onEdit={connection => setDialog({ connection })}
    onDuplicate={saved} onDeleted={deleted} onDisconnect={id => disconnectCurrent(id, true)} onConnect={async id => { await api.dbDatabases(id); select(id); }} />;

  /** The filter sits right under the tree's header (S-VI-13); DbView owns its value and its ref, DbTree and the reconnect notice place it. */
  const filterField = <input ref={filterInput} className="input input-compact" type="search" aria-label={t("db.filter")} placeholder={t("db.filter")}
    value={filter} readOnly={disconnected || disconnect?.pending} onChange={event => setFilter(event.target.value)} />;

  const notice = current ? reconnectNotice(current.id) : undefined;

  return <>
    {dropped > 0 && <p className="db-query-message" role="status">{t("db.workspace.dropped", { count: dropped })}
      <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("db.workspace.dismiss")} onClick={() => useDbWorkspace.setState({ dropped: 0 })}><Icon name="x" size={12} /></button></p>}
    {trimmed && <p className="db-query-message" role="status">{t("db.workspace.trimmed")}
      <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("db.workspace.dismiss")} onClick={() => useDbWorkspace.setState({ trimmed: false })}><Icon name="x" size={12} /></button></p>}
    {current ? (
      <section className="db-view" aria-label={t("db.title")}>
        <aside className="db-panel" style={{ width }}>
          <div className="db-controls">{connectionList}</div>
          <div ref={tree} className="db-tree-scroll">
            {disconnect?.id === current.id && disconnect.pending === false && <DbFailure error={disconnect.error} retry={() => void disconnectCurrent(current.id)} />}
            {notice ? <>
              <div className="db-tree-header"><TreeTitle name={current.name} /></div>
              <div className="db-tree-filter">{filterField}</div>
              {notice}
            </> : <DbTree key={JSON.stringify([current.id, current.host, current.port, current.database, current.username])}
              connectionId={current.id} title={current.name} filterField={filterField} filter={filter} selected={tabs.active}
              database={selectedDatabase?.name ?? current.database} catalogs={catalogs}
              onRefresh={database => readCatalog(current.id, database, true)}
              onDatabase={name => { setSelectedDatabase({ connectionId: current.id, name }); readCatalog(current.id, name); }}
              recent={workspace.recent[current.id] ?? []}
              onQuery={target => openQuery(current, target)}
              onOpen={(location, pin) => openObject(location, current.id, pin)} />}
          </div>
        </aside>
        <PanelSeparator width={width} onChange={setWidth} />
        <DbTabs visible={visible} state={tabs} connections={connections} reconnectNotice={reconnectNotice} catalog={catalog} catalogs={catalogs}
          takeRunRequest={takeRunRequest}
          onPin={id => useDbWorkspace.getState().patchTab(id, { preview: false })}
          closingCursors={closingCursors.current}
          closeFailure={closeError && <DbFailure error={closeError.error} retry={() => closeCursor(closeError.id)} />}
          onNew={() => openQuery(current)} newDisabled={disconnected || Boolean(disconnect?.pending)} currentName={current.name}
          onFocusTree={() => (tree.current?.querySelector<HTMLElement>('[role="treeitem"]') ?? filterInput.current)?.focus()}
          onSelect={id => setTabs(state => ({ ...state, active: id }))}
          onRename={(id, name) => setTabs(state => ({
            ...state, all: state.all.map(tab => tab.id === id && !("location" in tab) ? { ...tab, name } : tab),
          }))}
          onCatalogRefresh={(id, database) => readCatalog(id, database, true)}
          onClose={(tab, next) => {
            setTabs(next);
            closeTab(tab);
          }} />
      </section>
    ) : (
      <section className="main-empty">
        <Icon name="database" size={32} strokeWidth={1.5} />
        <h1>{t("db.emptyTitle")}</h1>
        <p>{t("db.emptyHelp")}</p>
        {connectionList}
      </section>
    )}
    {visible && dialog && <ConnectionDialog connection={dialog.connection} startWithUri={dialog.startWithUri}
      onClose={() => setDialog(undefined)}
      onSaved={saved} onDeleted={deleted} />}
  </>;
}

function PanelSeparator({ width, onChange }: { width: number; onChange: (width: number) => void }) {
  const t = useT();
  const drag = useRef<{ pointer: number; x: number; width: number } | undefined>(undefined);
  return <div className="db-resize" role="separator" tabIndex={0} aria-label={t("db.panelWidth")}
    aria-orientation="vertical" aria-valuemin={MIN_WIDTH} aria-valuemax={MAX_WIDTH} aria-valuenow={width}
    onKeyDown={event => {
      if (composing(event)) return;
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      onChange(clamp(width + (event.key === "ArrowLeft" ? -8 : 8)));
    }}
    onPointerDown={event => {
      if (event.button !== 0 || drag.current) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      drag.current = { pointer: event.pointerId, x: event.clientX, width };
    }}
    onPointerMove={event => {
      const start = drag.current;
      if (start?.pointer === event.pointerId) onChange(clamp(start.width + event.clientX - start.x));
    }}
    onLostPointerCapture={event => { if (drag.current?.pointer === event.pointerId) drag.current = undefined; }} />;
}

function DbTabs({ state, connections, reconnectNotice, onFocusTree, onSelect, onClose, onNew, newDisabled, currentName,
  onRename, catalog, catalogs, onCatalogRefresh, closeFailure, closingCursors, visible, onPin, takeRunRequest }: {
  onPin(id: string): void; takeRunRequest(id: string): boolean;
  visible: boolean;
  state: TabsState; connections: DbConnection[]; reconnectNotice(id: string): JSX.Element | undefined;
  onFocusTree(): void; onSelect(id: string): void; onClose(tab: Tab, state: TabsState): void;
  onNew(): void; newDisabled: boolean; currentName: string; onRename(id: string, name: string): void;
  catalog: Record<string, QueryCatalog>; catalogs: Record<string, Load<DbCatalog>>; onCatalogRefresh(connectionId: string, database: string): void;
  closeFailure?: JSX.Element;
  closingCursors: ReadonlyMap<string, Promise<void>>;
}) {
  const t = useT();
  const prefix = useId();
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const [rename, setRename] = useState<string>();
  const tabs = state.all.flatMap(tab => {
    const connection = connections.find(item => item.id === tab.connectionId);
    return connection ? [{ ...tab, connection }] : [];
  });

  const labelFor = (tab: Tab) => "location" in tab ? `${tab.location.schema}.${objectLabel(tab.location.object)}`
    : tab.name ?? t("db.query.name", { number: tab.number });

  function close(tab: Tab, restoreFocus: boolean) {
    const next = withoutTabs(state, item => item.id === tab.id);
    if (rename === tab.id) setRename(undefined);
    if (restoreFocus) {
      const active = next.active ? buttons.current.get(next.active) : undefined;
      if (active) active.focus();
      else onFocusTree();
    }
    onClose(tab, next);
  }

  function finishRename(id: string, value?: string, focus = true) {
    const name = value?.trim();
    if (name) onRename(id, name);
    setRename(undefined);
    if (focus) queueMicrotask(() => buttons.current.get(id)?.focus());
  }

  function move(event: KeyboardEvent, index: number) {
    if (composing(event)) return;
    let next;
    switch (event.key) {
      case "ArrowRight": next = (index + 1) % tabs.length; break;
      case "ArrowLeft": next = (index + tabs.length - 1) % tabs.length; break;
      case "Home": next = 0; break;
      case "End": next = tabs.length - 1; break;
      default: return;
    }
    const target = tabs[next];
    if (!target) return;
    event.preventDefault();
    onSelect(target.id);
    buttons.current.get(target.id)?.focus();
  }

  return <div className="db-workspace">
    <div className="db-tab-strip">
      <div className="db-tabs" role="tablist" aria-label={t("db.tabs")}>
        {tabs.map((tab, index) => {
          const { id, connection } = tab;
          const label = labelFor(tab);
          const query = !("location" in tab);
          const active = state.active === id;
          return <div className="db-tab" role="presentation" key={id}
            onAuxClick={event => { if (event.button === 1) { event.preventDefault(); close(tab, false); } }}>
            <Tooltip content={label}>
              <button type="button" className={`btn btn-ghost btn-sm db-tab-button${tab.preview ? " db-preview" : ""}`} role="tab" id={`${prefix}-tab-${index}`}
                aria-selected={active} aria-controls={`${prefix}-panel-${index}`} tabIndex={active ? 0 : -1}
                ref={element => { if (element) buttons.current.set(id, element); else buttons.current.delete(id); }}
                aria-keyshortcuts={query ? "F2" : undefined} hidden={rename === id}
                onClick={() => onSelect(id)} onDoubleClick={() => { if (query) setRename(id); else onPin(id); }} onKeyDown={event => {
                  if (query && event.key === "F2" && !composing(event)) {
                    event.preventDefault();
                    setRename(id);
                  } else move(event, index);
                }}>
                <span className="db-ellipsis">{label}</span>
                <EnvironmentTag environment={connection.environment} />
                <span className={`db-mode${connection.write_enabled ? " db-mode-write" : ""}`}>{t(connection.write_enabled ? "db.write" : "db.readonly")}</span>
              </button>
            </Tooltip>
            {rename === id && <input className="input input-compact db-tab-rename" aria-label={t("db.query.rename")}
              defaultValue={label} autoFocus onFocus={event => event.currentTarget.select()}
              onBlur={event => finishRename(id, event.currentTarget.value, false)} onKeyDown={event => {
                if (composing(event) || (event.key !== "Enter" && event.key !== "Escape")) return;
                event.preventDefault();
                finishRename(id, event.key === "Enter" ? event.currentTarget.value : undefined);
              }} />}
            <Tooltip content={t("db.closeTab", { name: label })}>
              <button className="btn btn-ghost btn-icon-xs" type="button" aria-label={t("db.closeTab", { name: label })}
                onClick={() => close(tab, true)}><Icon name="x" size={12} /></button>
            </Tooltip>
          </div>;
        })}
      </div>
      <Tooltip content={t("db.query.new")}>
        <button className="btn btn-ghost btn-icon-sm" type="button" aria-label={t("db.query.new")} disabled={newDisabled} onClick={onNew}>
          <Icon name="plus" size={16} />
        </button>
      </Tooltip>
    </div>
    {closeFailure}
    {tabs.length === 0 && <div className="db-empty">
      <Icon name="database" size={32} strokeWidth={1.5} />
      <h2>{t("db.choose")}</h2>
      <p>{t("db.chooseHelp", { name: currentName })}</p>
      <button type="button" className="btn btn-default btn-sm" disabled={newDisabled} onClick={onNew}><Icon name="plus" size={14} />{t("db.openSql")}</button>
    </div>}
    {tabs.map((tab, index) => (
        <div className={`db-tab-panel${"location" in tab ? "" : " db-query-panel"}`} key={tab.id} role="tabpanel" id={`${prefix}-panel-${index}`}
          aria-labelledby={`${prefix}-tab-${index}`} hidden={state.active !== tab.id}>
          {"location" in tab
            ? <DbTable tabId={tab.id} active={visible && state.active === tab.id} closing={closingCursors.get(dataTabId(tab.id))}
                connectionId={tab.connectionId} location={tab.location} label={labelFor(tab)}
                blocked={reconnectNotice(tab.connectionId)} />
            : <DbQuery tabId={tab.id} connection={tab.connection} database={tab.database} label={labelFor(tab)} active={visible && state.active === tab.id}
                catalog={catalogs[JSON.stringify([tab.connectionId, tab.database])]}
                takeRunRequest={takeRunRequest}
                onCatalogRefresh={() => onCatalogRefresh(tab.connectionId, tab.database)}
                blocked={reconnectNotice(tab.connectionId)} completions={catalog[JSON.stringify([tab.connectionId, tab.database])] && {
                  ...catalog[JSON.stringify([tab.connectionId, tab.database])]!, defaultSchema: tab.defaultSchema,
                }} />}
        </div>
    ))}
  </div>;
}
