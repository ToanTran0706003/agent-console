import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type JSX, type KeyboardEvent } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import type { DbObject } from "../../bindings/DbObject";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { PROJECT_COLORS } from "../sidebar/colors";
import { ConnectionDialog } from "./ConnectionDialog";
import { DbQuery } from "./DbQuery";
import { DbTable } from "./DbTable";
import { DbTree } from "./DbTree";
import { dataTabId, hasStructure, objectKey, objectLabel, type ObjectLocation, type QueryCatalog } from "./catalog";
import { DbFailure, DbLoading, DbReconnect, useDbRequest } from "./requests";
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
function connectionColor({ color }: DbConnection): CSSProperties {
  return { "--db-connection-color": PROJECT_COLORS.find(swatch => swatch === color) ?? "var(--muted-foreground)" } as CSSProperties;
}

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
  const [menu, setMenu] = useState(false);
  const picker = useRef<HTMLButtonElement>(null);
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
  const [catalog, setCatalog] = useState<Record<string, QueryCatalog>>({});
  const [closeError, setCloseError] = useState<{ id: string; error: unknown }>();
  const nextQuery = useRef(1);
  const openCursors = useRef(new Set<string>());
  const closingCursors = useRef(new Map<string, Promise<void>>());
  const mounted = useRef(false);
  const load = useCallback(() => api.dbConnectionsList(), [api]);
  const list = useDbRequest(load);
  const latestList = useRef<DbConnection[]>([]);
  const validated = useRef(false);
  const [savedConnections, setSavedConnections] = useState<{ base: DbConnection[]; data: DbConnection[] }>();

  useLayoutEffect(() => {
    if (list.state.status === "ready") {
      latestList.current = list.state.data;
      useDbWorkspace.getState().initialize(list.state.data);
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
    if (!initialized || validated.current) return;
    validated.current = true;
    const restored = useDbWorkspace.getState().workspace.tabs;
    for (const tab of restored) { const id = cursorTabId(tab); if (id) openCursors.current.add(id); }
    const ids = [...new Set(restored.map(tab => tab.connectionId))];
    let live = true;
    void Promise.all(ids.map(async connectionId => {
      try { return { connectionId, databases: await api.dbDatabases(connectionId) }; }
      catch { return undefined; } // An unreachable connection is not evidence its database was deleted.
    })).then(results => {
      if (!live) return;
      const deleted = new Set(restored.filter(tab => {
        const known = results.find(item => item?.connectionId === tab.connectionId);
        return known && !known.databases.includes(tab.kind === "query" ? tab.database : tab.location.database);
      }).map(tab => tab.id));
      if (!deleted.size) return;
      useDbWorkspace.setState(state => ({ dropped: state.dropped + deleted.size }));
      update(w => {
        const tabs = w.tabs.filter(tab => !deleted.has(tab.id));
        const selectedDatabase = { ...w.selectedDatabase };
        for (const item of results) if (item && !item.databases.includes(selectedDatabase[item.connectionId] ?? "")) delete selectedDatabase[item.connectionId];
        return { ...w, tabs, selectedDatabase, activeTabId: deleted.has(w.activeTabId ?? "") ? tabs.at(-1)?.id ?? null : w.activeTabId };
      });
    });
    return () => { live = false; validated.current = false; };
  }, [api, initialized, update]);
  const cacheSchemas = useCallback((connectionId: string, database: string, schemas: string[]) => {
    const key = JSON.stringify([connectionId, database]);
    setCatalog(current => ({ ...current, [key]: { ...current[key], schemas, tables: current[key]?.tables ?? [] } }));
  }, []);
  const cacheObjects = useCallback((connectionId: string, database: string, schema: string, objects: DbObject[]) => {
    const key = JSON.stringify([connectionId, database]);
    setCatalog(current => {
      const previous = current[key];
      const tables = objects.filter(object => hasStructure(object.kind)).map(({ name }) => ({
        schema, name, columns: previous?.tables.find(table => table.schema === schema && table.name === name)?.columns,
      }));
      const functions = new Set(objects.filter(object => object.kind === "function" || object.kind === "aggregate").map(object => object.name));
      return { ...current, [key]: {
        schemas: previous?.schemas ?? [schema], tables: [...(previous?.tables.filter(table => table.schema !== schema) ?? []), ...tables],
        functions: [...(previous?.functions?.filter(fn => fn.schema !== schema) ?? []), ...[...functions].map(name => ({ schema, name }))],
      } };
    });
  }, []);
  const cacheColumns = useCallback((connectionId: string, { database, schema, object }: ObjectLocation, columns: string[]) => {
    const key = JSON.stringify([connectionId, database]);
    setCatalog(current => {
      const previous = current[key];
      if (!previous) return current;
      return { ...current, [key]: {
        ...previous, tables: previous.tables.map(table => table.schema === schema && table.name === object.name ? { ...table, columns } : table),
      } };
    });
  }, []);
  useEffect(() => {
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

  async function disconnectCurrent(id: string) {
    if (disconnect?.pending) return;
    setDisconnect({ id, pending: true });
    try {
      await api.dbDisconnect(id);
      setDisconnectedIds(ids => new Set(ids).add(id));
      setFilter("");
      setDisconnect(undefined);
    } catch (error) {
      setDisconnect({ id, pending: false, error });
    }
  }

  function openObject(location: ObjectLocation, connectionId: string) {
    const id = objectKey(location, connectionId);
    if (hasStructure(location.object.kind)) {
      const cursor = dataTabId(id);
      openCursors.current.add(cursor);
      if (closeError?.id === cursor) setCloseError(undefined);
    }
    setTabs(state => ({
      active: id,
      all: state.all.some(tab => tab.id === id) ? state.all : [...state.all, { kind: "object", id, connectionId, location, mode: "data", preview: false }],
    }));
  }

  function openQuery(connection: DbConnection) {
    const id = crypto.randomUUID();
    const database = selectedDatabase?.connectionId === connection.id ? selectedDatabase.name : connection.database;
    const number = Math.max(nextQuery.current++, ...tabs.all.map(tab => tab.kind === "query" ? tab.number + 1 : 1));
    openCursors.current.add(id);
    setTabs(state => ({ active: id, all: [...state.all, { kind: "query", id, connectionId: connection.id, database, number, sql: "" }] }));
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
    useDbWorkspace.setState(state => ({ memory: Object.fromEntries(Object.entries(state.memory).filter(([id]) => id !== tab.id && id !== dataTabId(tab.id))) }));
    const id = cursorTabId(tab);
    if (id !== undefined) closeCursor(id);
  }

  function closeConnectionTabs(connectionId: string) {
    for (const tab of tabs.all) {
      if (tab.connectionId === connectionId) closeTab(tab);
    }
    setTabs(state => withoutTabs(state, tab => tab.connectionId === connectionId));
    setCatalog(state => Object.fromEntries(Object.entries(state)
      .filter(([key]) => (JSON.parse(key) as string[])[0] !== connectionId)));
  }

  return <>
    {dropped > 0 && <p className="db-query-message" role="status">{t("db.workspace.dropped", { count: dropped })}</p>}
    {trimmed && <p className="db-query-message" role="status">{t("db.workspace.trimmed")}</p>}
    {current ? (
      <section className="db-view" aria-label={t("db.title")}>
        <aside className="db-panel" style={{ width }}>
          <div className="db-controls">
            <Tooltip content={current.name}>
              <button ref={picker} className="btn btn-ghost btn-xs db-picker" type="button" aria-label={current.name}
                aria-haspopup="menu" aria-expanded={menu} disabled={disconnect?.pending} onClick={() => setMenu(value => !value)}>
                <span className="db-connection-dot" style={connectionColor(current)} aria-hidden="true" />
                <span className="db-ellipsis">{current.name}</span><Icon name="chevd" size={12} />
              </button>
            </Tooltip>
            {visible && menu && <Menu label={t("db.connections")} anchor={picker.current ?? undefined} onClose={() => setMenu(false)}
              items={[
                ...connections.map(connection => ({
                  kind: "item" as const, label: connection.name, checked: connection.id === current.id, onSelect: () => select(connection.id),
                })),
                { kind: "sep" },
                { kind: "item", icon: "plus", label: t("db.add"), onSelect: () => setDialog({ connection: null }) },
                { kind: "item", icon: "sliders", label: t("db.edit"), onSelect: () => setDialog({ connection: current }) },
                { kind: "item", icon: "stop", label: t("db.disconnect"), disabled: disconnected,
                  onSelect: () => void disconnectCurrent(current.id) },
              ]} />}
            <input ref={filterInput} className="input input-compact" type="search" aria-label={t("db.filter")} placeholder={t("db.filter")}
              value={filter} readOnly={disconnected || disconnect?.pending} onChange={event => setFilter(event.target.value)} />
          </div>
          <div ref={tree} className="db-tree-scroll">
            {disconnect?.id === current.id && disconnect.pending === false && <DbFailure error={disconnect.error} retry={() => void disconnectCurrent(current.id)} />}
            {reconnectNotice(current.id) ?? <DbTree key={JSON.stringify([current.id, current.host, current.port, current.database, current.username])}
              connectionId={current.id} filter={filter} selected={tabs.active}
              onDatabase={name => setSelectedDatabase({ connectionId: current.id, name })}
              onSchemas={cacheSchemas} onObjects={cacheObjects}
              onOpen={location => openObject(location, current.id)} />}
          </div>
        </aside>
        <PanelSeparator width={width} onChange={setWidth} />
        <DbTabs visible={visible} state={tabs} connections={connections} reconnectNotice={reconnectNotice} catalog={catalog}
          closingCursors={closingCursors.current}
          closeFailure={closeError && <DbFailure error={closeError.error} retry={() => closeCursor(closeError.id)} />}
          onNew={() => openQuery(current)} newDisabled={disconnected || Boolean(disconnect?.pending)}
          onFocusTree={() => (tree.current?.querySelector<HTMLElement>('[role="treeitem"]') ?? filterInput.current)?.focus()}
          onSelect={id => setTabs(state => ({ ...state, active: id }))}
          onRename={(id, name) => setTabs(state => ({
            ...state, all: state.all.map(tab => tab.id === id && !("location" in tab) ? { ...tab, name } : tab),
          }))}
          onColumns={cacheColumns}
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
        <div className="db-empty-actions">
          <button className="btn btn-default btn-sm" type="button"
            onClick={() => setDialog({ connection: null, startWithUri: false })}>{t("db.emptyAdd")}</button>
          <button className="btn btn-outline btn-sm" type="button"
            onClick={() => setDialog({ connection: null, startWithUri: true })}>{t("db.pasteUri")}</button>
        </div>
      </section>
    )}
    {visible && dialog && <ConnectionDialog connection={dialog.connection} startWithUri={dialog.startWithUri}
      onClose={() => setDialog(undefined)}
      onSaved={connection => {
        const base = latestList.current;
        setSavedConnections(saved => {
          const data = saved?.base === base ? saved.data : base;
          return { base, data: data.some(item => item.id === connection.id)
            ? data.map(item => item.id === connection.id ? connection : item)
            : [...data, connection] };
        });
        const previous = dialog.connection;
        if (previous && (previous.host !== connection.host || previous.port !== connection.port ||
          previous.database !== connection.database || previous.username !== connection.username)) {
          // Close tabs from the old target. Their object names may not exist on the new target.
          closeConnectionTabs(connection.id);
          update(w => ({ ...w, selectedDatabase: Object.fromEntries(Object.entries(w.selectedDatabase).filter(([id]) => id !== connection.id)) }));
          setFilter("");
        }
        setDialog(undefined);
        setRequestedId(connection.id);
        setDisconnect(undefined);
        if (connection.id !== current?.id) setFilter("");
        list.retry({ keepReady: true });
      }}
      onDeleted={id => {
        setDialog(undefined);
        if (id === current?.id) {
          setRequestedId(undefined);
          setDisconnect(undefined);
          setFilter("");
        }
        reconnect(id);
        update(w => ({ ...w, selectedDatabase: Object.fromEntries(Object.entries(w.selectedDatabase).filter(([key]) => key !== id)) }));
        closeConnectionTabs(id);
        list.retry();
      }} />}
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

function DbTabs({ state, connections, reconnectNotice, onFocusTree, onSelect, onClose, onNew, newDisabled,
  onRename, catalog, onColumns, closeFailure, closingCursors, visible }: {
  visible: boolean;
  state: TabsState; connections: DbConnection[]; reconnectNotice(id: string): JSX.Element | undefined;
  onFocusTree(): void; onSelect(id: string): void; onClose(tab: Tab, state: TabsState): void;
  onNew(): void; newDisabled: boolean; onRename(id: string, name: string): void;
  catalog: Record<string, QueryCatalog>; onColumns(connectionId: string, location: ObjectLocation, columns: string[]): void;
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
          return <div className="db-tab" role="presentation" key={id} style={connectionColor(connection)}
            onAuxClick={event => { if (event.button === 1) { event.preventDefault(); close(tab, false); } }}>
            <Tooltip content={label}>
              <button type="button" className="btn btn-ghost btn-sm db-tab-button" role="tab" id={`${prefix}-tab-${index}`}
                aria-selected={active} aria-controls={`${prefix}-panel-${index}`} tabIndex={active ? 0 : -1}
                ref={element => { if (element) buttons.current.set(id, element); else buttons.current.delete(id); }}
                aria-keyshortcuts={query ? "F2" : undefined} hidden={rename === id}
                onClick={() => onSelect(id)} onDoubleClick={() => { if (query) setRename(id); }} onKeyDown={event => {
                  if (query && event.key === "F2" && !composing(event)) {
                    event.preventDefault();
                    setRename(id);
                  } else move(event, index);
                }}>
                <span className="db-ellipsis">{label}</span>
                <span className={`badge badge-secondary db-mode${connection.write_enabled ? " db-mode-write" : ""}`}>
                  <Icon name={connection.write_enabled ? "alert" : "eye"} size={12} />{t(connection.write_enabled ? "db.write" : "db.readonly")}
                </span>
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
    {tabs.length === 0 && <p className="db-hint">{t("db.choose")}</p>}
    {tabs.map((tab, index) => (
        <div className={`db-tab-panel${"location" in tab ? "" : " db-query-panel"}`} key={tab.id} role="tabpanel" id={`${prefix}-panel-${index}`}
          aria-labelledby={`${prefix}-tab-${index}`} hidden={state.active !== tab.id}>
          {"location" in tab
            ? <DbTable tabId={tab.id} active={visible && state.active === tab.id} closing={closingCursors.get(dataTabId(tab.id))}
                connectionId={tab.connectionId} location={tab.location} label={labelFor(tab)} onColumns={onColumns}
                blocked={reconnectNotice(tab.connectionId)} />
            : <DbQuery tabId={tab.id} connection={tab.connection} database={tab.database} label={labelFor(tab)} active={visible && state.active === tab.id}
                blocked={reconnectNotice(tab.connectionId)} completions={catalog[JSON.stringify([tab.connectionId, tab.database])]} />}
        </div>
    ))}
  </div>;
}
