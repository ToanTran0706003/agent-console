import { useCallback, useEffect, useId, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { PROJECT_COLORS } from "../sidebar/colors";
import { ConnectionDialog } from "./ConnectionDialog";
import { DbTable } from "./DbTable";
import { DbTree } from "./DbTree";
import { objectKey, objectLabel, type ObjectLocation } from "./catalog";
import { DbFailure, DbLoading, useDbRequest } from "./requests";
import "./db.css";

type TableTab = { id: string; connectionId: string; location: ObjectLocation };
type TabsState = { all: TableTab[]; active: string | null };
type DialogTarget = { connection: DbConnection | null; startWithUri?: boolean };

const WIDTH_KEY = "ac.db.panelWidth";
const MIN_WIDTH = 240;
const MAX_WIDTH = 360;
const DEFAULT_WIDTH = 280;
const clamp = (width: number) => Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.round(width)));

function savedWidth() {
  try {
    const saved = Number(localStorage.getItem(WIDTH_KEY) ?? DEFAULT_WIDTH);
    return Number.isFinite(saved) ? clamp(saved) : DEFAULT_WIDTH;
  } catch {
    return DEFAULT_WIDTH;
  }
}

function connectionColor({ color }: DbConnection): CSSProperties {
  return { "--db-connection-color": PROJECT_COLORS.find(swatch => swatch === color) ?? "var(--muted-foreground)" } as CSSProperties;
}

function withoutTabs(state: TabsState, remove: (tab: TableTab) => boolean): TabsState {
  const index = state.all.findIndex(tab => tab.id === state.active);
  const all = state.all.filter(tab => !remove(tab));
  return { all, active: all.some(tab => tab.id === state.active) ? state.active : all[Math.min(index, all.length - 1)]?.id ?? null };
}

export default function DbView() {
  const api = useApi();
  const t = useT();
  const [width, setWidth] = useState(savedWidth);
  const [requestedId, setRequestedId] = useState<string>();
  const [disconnectedId, setDisconnectedId] = useState<string>();
  const [disconnect, setDisconnect] = useState<{ pending: true } | { pending: false; error: unknown }>();
  const [menu, setMenu] = useState(false);
  const picker = useRef<HTMLButtonElement>(null);
  const [dialog, setDialog] = useState<DialogTarget>();
  const [filter, setFilter] = useState("");
  const [tabs, setTabs] = useState<TabsState>({ all: [], active: null });
  const load = useCallback(() => api.dbConnectionsList(), [api]);
  const list = useDbRequest(load);

  useEffect(() => {
    try { localStorage.setItem(WIDTH_KEY, String(width)); }
    catch { /* The current width still works when storage is unavailable. */ }
  }, [width]);

  if (list.state.status === "loading") return <DbLoading region="view" />;
  if (list.state.status === "error") return <DbFailure error={list.state.error} retry={list.retry} page />;
  const connections = list.state.data;
  const current = connections.find(connection => connection.id === requestedId) ?? connections[0];
  const disconnected = current?.id === disconnectedId;

  function select(id: string) {
    if (id !== current?.id || disconnected) setFilter("");
    setRequestedId(id);
    setDisconnectedId(undefined);
    setDisconnect(undefined);
  }

  async function disconnectCurrent(id: string) {
    if (disconnect?.pending) return;
    setDisconnect({ pending: true });
    try {
      await api.dbDisconnect(id);
      setDisconnectedId(id);
      setFilter("");
      setDisconnect(undefined);
    } catch (error) {
      setDisconnect({ pending: false, error });
    }
  }

  function openObject(location: ObjectLocation, connectionId: string) {
    const id = objectKey(location, connectionId);
    setTabs(state => ({
      active: id,
      all: state.all.some(tab => tab.id === id) ? state.all : [...state.all, { id, connectionId, location }],
    }));
  }

  return <>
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
            {menu && <Menu label={t("db.connections")} anchor={picker.current ?? undefined} onClose={() => setMenu(false)}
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
            <input className="input input-compact" type="search" aria-label={t("db.filter")} placeholder={t("db.filter")}
              value={filter} disabled={disconnected} onChange={event => setFilter(event.target.value)} />
          </div>
          <div className="db-tree-scroll">
            {disconnect?.pending === false && <DbFailure error={disconnect.error} retry={() => void disconnectCurrent(current.id)} />}
            {disconnected ? <div className="db-reconnect">
              <p>{t("db.disconnected")}</p>
              <button className="btn btn-outline btn-sm" type="button" onClick={() => select(current.id)}>{t("db.connect")}</button>
            </div> : <DbTree key={current.id} connectionId={current.id} filter={filter} selected={tabs.active}
              onOpen={location => openObject(location, current.id)} />}
          </div>
        </aside>
        <PanelSeparator width={width} onChange={setWidth} />
        <DbTabs state={tabs} connections={connections}
          onSelect={id => setTabs(state => ({ ...state, active: id }))}
          onClose={id => setTabs(state => withoutTabs(state, tab => tab.id === id))} />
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
    {dialog && <ConnectionDialog connection={dialog.connection} startWithUri={dialog.startWithUri}
      onClose={() => setDialog(undefined)}
      onSaved={connection => {
        setDialog(undefined);
        select(connection.id);
        list.retry();
      }}
      onDeleted={id => {
        setDialog(undefined);
        if (id === current?.id) {
          setRequestedId(undefined);
          setDisconnectedId(undefined);
          setDisconnect(undefined);
          setFilter("");
        }
        setTabs(state => withoutTabs(state, tab => tab.connectionId === id));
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

function DbTabs({ state, connections, onSelect, onClose }: {
  state: TabsState; connections: DbConnection[]; onSelect(id: string): void; onClose(id: string): void;
}) {
  const t = useT();
  const prefix = useId();
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const tabs = state.all.flatMap(tab => {
    const connection = connections.find(item => item.id === tab.connectionId);
    return connection ? [{ ...tab, connection }] : [];
  });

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
    {tabs.length === 0 ? <p className="db-hint">{t("db.choose")}</p> : <>
      <div className="db-tabs" role="tablist" aria-label={t("db.tabs")}>
        {tabs.map(({ id, connection, location }, index) => {
          const label = `${location.schema}.${objectLabel(location.object)}`;
          const active = state.active === id;
          return <div className="db-tab" role="presentation" key={id} style={connectionColor(connection)}
            onAuxClick={event => { if (event.button === 1) { event.preventDefault(); onClose(id); } }}>
            <Tooltip content={label}>
              <button type="button" className="btn btn-ghost btn-sm db-tab-button" role="tab" id={`${prefix}-tab-${index}`}
                aria-selected={active} aria-controls={`${prefix}-panel-${index}`} tabIndex={active ? 0 : -1}
                ref={element => { if (element) buttons.current.set(id, element); else buttons.current.delete(id); }}
                onClick={() => onSelect(id)} onKeyDown={event => move(event, index)}>
                <span className="db-ellipsis">{label}</span>
                <span className={`badge badge-secondary db-mode${connection.write_enabled ? " db-mode-write" : ""}`}>
                  <Icon name={connection.write_enabled ? "alert" : "eye"} size={12} />{t(connection.write_enabled ? "db.write" : "db.readonly")}
                </span>
              </button>
            </Tooltip>
            <Tooltip content={t("db.closeTab", { name: label })}>
              <button className="btn btn-ghost btn-icon-xs" type="button" aria-label={t("db.closeTab", { name: label })}
                onClick={() => onClose(id)}><Icon name="x" size={12} /></button>
            </Tooltip>
          </div>;
        })}
      </div>
      {tabs.map(({ id, connectionId, location }, index) => (
        <div className="db-tab-panel" key={id} role="tabpanel" id={`${prefix}-panel-${index}`}
          aria-labelledby={`${prefix}-tab-${index}`} hidden={state.active !== id}>
          <DbTable connectionId={connectionId} location={location} label={`${location.schema}.${objectLabel(location.object)}`} />
        </div>
      ))}
    </>}
  </div>;
}
