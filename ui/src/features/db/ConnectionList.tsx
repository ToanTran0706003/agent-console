import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import type { DbConnectionState } from "../../bindings/DbConnectionState";
import type { DbEnvironment } from "../../bindings/DbEnvironment";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { StateGlyph } from "../../ui/StateGlyph";
import { Tooltip } from "../../ui/Tooltip";
import { DbFailure } from "./requests";

/** The environment as plain text (S-VI-13): PROD in red and STAGING in amber; a development or unnamed connection draws nothing. No fill, no border, no icon. */
export function EnvironmentTag({ environment }: { environment: DbEnvironment }) {
  const t = useT();
  return environment === "prod" || environment === "staging"
    ? <span className={`db-environment db-environment-${environment}`}>{t(`db.connection.environment.${environment}`)}</span>
    : null;
}

type ConnectionKind = "connected" | "idle" | "failed" | "unavailable" | "loading";

/**
 * The status of a connection as a shape, never by colour alone (S-VI-13): a filled dot is connected, a hollow dot is not connected
 * or not known, the cross of the sidebar's failed state is a failure, and the working glyph is a status still being read.
 * The words live in the row's description and its tooltip.
 */
export function ConnectionMark({ kind }: { kind: ConnectionKind }) {
  const shape = kind === "connected" ? "filled" : kind === "failed" ? "fail" : kind === "loading" ? "work" : "hollow";
  return <span className={`db-connection-mark${kind === "failed" ? " db-connection-mark-failed" : ""}`} data-shape={shape} aria-hidden="true">
    {kind === "failed" ? <StateGlyph visual="fail" /> : kind === "loading" ? <StateGlyph visual="work" /> : null}
  </span>;
}

export function ConnectionList({ connections, currentId, visible, disconnectedIds, onSelect, onAdd, onEdit, onDuplicate, onDeleted, onConnect, onDisconnect }: {
  connections: DbConnection[]; currentId?: string; visible: boolean; disconnectedIds: ReadonlySet<string>;
  onSelect(id: string): void; onAdd(uri: boolean): void; onEdit(connection: DbConnection): void;
  onDuplicate(connection: DbConnection): void; onDeleted(id: string): void;
  onConnect(id: string): Promise<void>; onDisconnect(id: string): Promise<void>;
}) {
  const api = useApi(); const t = useT();
  const listId = useId();
  const [states, setStates] = useState<DbConnectionState[]>();
  const [statusError, setStatusError] = useState<unknown>();
  const [actionError, setActionError] = useState<unknown>();
  const [attempt, setAttempt] = useState(0);
  const [menu, setMenu] = useState<{ connection: DbConnection; anchor: HTMLElement }>();
  const [busy, setBusy] = useState(false);
  const inFlight = useRef(false);
  const mounted = useRef(false);
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const focus = useRef<string | undefined>(undefined);
  const refresh = useRef<() => Promise<void>>(async () => {});
  const retryAction = useRef<() => Promise<void>>(async () => {});
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
  useEffect(() => {
    if (!visible) return;
    let live = true; let request = 0;
    async function read() {
      if (document.hidden) return;
      const number = ++request;
      try {
        const result = await api.dbConnectionStatus();
        if (live && number === request) { setStates(result); setStatusError(undefined); }
      } catch (error) { if (live && number === request) setStatusError(error); }
    }
    refresh.current = read;
    void read();
    const timer = window.setInterval(() => void read(), 30_000);
    const shown = () => { if (!document.hidden) void read(); };
    document.addEventListener("visibilitychange", shown);
    return () => { live = false; clearInterval(timer); document.removeEventListener("visibilitychange", shown); refresh.current = async () => {}; };
  }, [api, visible, connections, attempt]);
  useLayoutEffect(() => {
    if (!busy && focus.current && buttons.current.has(focus.current)) {
      buttons.current.get(focus.current)?.focus(); focus.current = undefined;
    }
  });

  async function perform(action: () => Promise<void>) {
    if (inFlight.current) return;
    retryAction.current = action;
    inFlight.current = true; setBusy(true); setActionError(undefined);
    try { await action(); }
    catch (error) { if (mounted.current) setActionError(error); }
    finally {
      inFlight.current = false;
      if (mounted.current) { setBusy(false); await refresh.current(); }
    }
  }
  const selected = menu?.connection;
  const status = selected && states?.find(state => state.id === selected.id)?.status;
  const canDisconnect = selected && !disconnectedIds.has(selected.id) && (status === "connected" || currentId === selected.id);
  return <section className="db-connection-list" aria-label={t("db.connection.listTitle")}>
    <div className="db-connection-heading"><span className="section-label">{t("db.connection.listTitle")}</span>
      <Tooltip content={t("db.add")}><button className="btn btn-ghost btn-icon-xs" type="button" aria-label={t("db.add")} disabled={busy} onClick={() => onAdd(false)}><Icon name="plus" size={14} /></button></Tooltip>
    </div>
    {statusError !== undefined && <DbFailure error={statusError} retry={() => setAttempt(n => n + 1)} />}
    {actionError !== undefined && <DbFailure error={actionError} retry={() => void perform(retryAction.current)} />}
    {connections.map(connection => {
      const status = states?.find(state => state.id === connection.id)?.status;
      const kind: ConnectionKind = statusError !== undefined ? "unavailable" : status === undefined ? "loading" : typeof status === "object" ? "failed" : status;
      const words = t(`db.connection.${kind}`);
      const statusId = `${listId}-status-${connection.id}`;
      return <div className="db-connection-row" key={connection.id}>
        <Tooltip content={`${connection.name} · ${words}`}><button type="button" className="btn btn-ghost db-connection-select" aria-label={connection.name}
          aria-describedby={statusId} aria-pressed={connection.id === currentId} disabled={busy} ref={node => { if (node) buttons.current.set(connection.id, node); else buttons.current.delete(connection.id); }}
          onClick={() => onSelect(connection.id)}>
          <ConnectionMark kind={kind} />
          <span className="db-ellipsis db-connection-name">{connection.name}</span>
          <EnvironmentTag environment={connection.environment} />
          <span id={statusId} className="sr-only">{words}</span>
        </button></Tooltip>
        <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("db.connection.actions", { name: connection.name })}
          aria-haspopup="menu" aria-expanded={menu?.connection.id === connection.id} disabled={busy}
          onClick={event => setMenu({ connection, anchor: event.currentTarget })}><Icon name="dots" size={14} /></button>
      </div>;
    })}
    {!connections.length && <div className="db-connection-empty">
      <button className="btn btn-default btn-sm" type="button" autoFocus onClick={() => onAdd(false)}>{t("db.emptyAdd")}</button>
      <button className="btn btn-outline btn-sm" type="button" onClick={() => onAdd(true)}>{t("db.pasteUri")}</button>
    </div>}
    {visible && menu && selected && <Menu label={t("db.connection.actions", { name: selected.name })} anchor={menu.anchor} onClose={() => setMenu(undefined)} items={[
      { kind: "item", label: t(canDisconnect ? "db.disconnect" : "db.connection.connect"), icon: canDisconnect ? "stop" : "zap",
        onSelect: () => void perform(() => canDisconnect ? onDisconnect(selected.id) : onConnect(selected.id)) },
      { kind: "item", label: t("db.edit"), icon: "sliders", onSelect: () => onEdit(selected) },
      { kind: "item", label: t("db.connection.duplicate"), icon: "copy", onSelect: () => void perform(async () => {
        const copy = await api.dbConnectionDuplicate(selected.id, t("db.connection.copyName", { name: selected.name }));
        if (mounted.current) { focus.current = copy.id; onDuplicate(copy); }
      }) },
      { kind: "item", label: t("db.conn.delete"), icon: "trash", danger: true, confirmLabel: t("db.connection.deleteConfirmAction"), onSelect: () => void perform(async () => {
        await api.dbConnectionDelete(selected.id);
        if (mounted.current) {
          focus.current = connections.find(c => c.id !== selected.id)?.id;
          onDeleted(selected.id);
        }
      }) },
    ]} />}
  </section>;
}
