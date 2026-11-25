import { useCallback, useId, useState, type ReactNode } from "react";
import type { DbTableInfo } from "../../bindings/DbTableInfo";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useDbWorkspace } from "../../state/dbWorkspace";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Tabs } from "../../ui/Tabs";
import { dataTabId, hasStructure, type ObjectLocation } from "./catalog";
import { DbData } from "./DbData";
import { DbFailure, DbLoading, useDbRequest } from "./requests";

function formatSize(bytes: number, locale: string) {
  const units = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
  let amount = bytes;
  let index = 0;
  while (amount >= 1024 && index < units.length - 1) {
    amount /= 1024;
    index++;
  }
  return { size: new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(amount), unit: units[index]! };
}

type ObjectPanel = {
  connectionId: string; location: ObjectLocation; blocked?: ReactNode;
  onColumns?(id: string, location: ObjectLocation, columns: string[]): void;
};

type Mode = "data" | "structure" | "ddl";

export function DbTable(props: ObjectPanel & { tabId: string; label: string; active: boolean; closing?: Promise<void> }) {
  const { location, label, active, tabId } = props;
  const t = useT();
  const id = useId();
  const saved = useDbWorkspace(state => state.workspace.tabs.find(tab => tab.id === tabId));
  const patch = useDbWorkspace(state => state.patchTab);
  const [localMode, setLocalMode] = useState<Mode>("data");
  const mode = saved?.kind === "object" ? saved.mode : localMode;
  const setMode = (mode: Mode) => { setLocalMode(mode); patch(tabId, { mode }); };
  const [dataOpened, setDataOpened] = useState(active && mode === "data");
  const [ddlOpened, setDdlOpened] = useState(false);
  const showData = mode === "data";
  if (active && showData && !dataOpened) setDataOpened(true);
  if (!hasStructure(location.object.kind)) return <>
    <div className="db-table-meta">{t(`db.kind.${location.object.kind}`)}</div>
    <Ddl {...props} />
  </>;

  return <>
    <div className="db-subtabs">
      <Tabs<Mode> label={t("db.tabSections", { name: label })} value={mode}
        items={[{ value: "data", label: t("db.data") }, { value: "structure", label: t("db.structure") }, { value: "ddl", label: t("db.ddl") }]}
        controls={id} onChange={next => { setMode(next); if (next === "ddl") setDdlOpened(true); }} />
    </div>
    <div id={id} role="tabpanel" aria-label={t(`db.${mode}`)} className={showData ? "db-table-data" : undefined}>
      <Relation {...props} showStructure={mode === "structure"} />
      {dataOpened && <div className="db-table-grid" hidden={!showData}>
        <DbData {...props} tabId={dataTabId(tabId)} active={active && showData} />
      </div>}
      {ddlOpened && <div hidden={mode !== "ddl"}><Ddl {...props} /></div>}
    </div>
  </>;
}

function Relation({ connectionId, location, showStructure, blocked, onColumns }: ObjectPanel & { showStructure: boolean }) {
  const api = useApi();
  const t = useT();
  const locale = useUi(state => locales[state.language]);
  const { database, schema, object } = location;
  const load = useCallback(async () => {
    const info = await api.dbTableInfo(connectionId, database, schema, object.name);
    onColumns?.(connectionId, location, info.columns.map(column => column.name));
    return info;
  }, [api, connectionId, database, schema, object.name, location, onColumns]);
  const request = useDbRequest(load, !blocked);
  const { state } = request;

  if (state.status !== "ready") return showStructure ? (
    blocked ?? (state.status === "loading" ? <DbLoading region="tab" /> : <DbFailure error={state.error} retry={request.retry} />)
  ) : <div className="db-table-meta">{t(`db.kind.${object.kind}`)}</div>;

  const info = state.data;
  return <>
    <div className="db-table-meta">
      <span>{t(`db.kind.${info.kind}`)}</span>
      <span>{info.row_estimate === null ? t("db.unanalyzed") : t("db.estimate", { count: info.row_estimate })}</span>
      {info.total_bytes !== null && <span>{t("db.size", formatSize(info.total_bytes, locale))}</span>}
    </div>
    {info.comment && <p className="db-comment">{info.comment}</p>}
    {showStructure && <Structure info={info} />}
  </>;
}

function Structure({ info }: { info: DbTableInfo }) {
  const t = useT();
  return <div className="db-structure">
    <Section title={t("db.columns")} rows={info.columns.map(column => (
      <li key={column.name}><strong>{column.name}</strong><code>{column.data_type}</code>
        <span className="badge badge-secondary">{t(column.nullable ? "db.nullable" : "db.notNull")}</span>
        {column.default !== null && <code>{column.default}</code>}
        {column.comment && <span className="db-muted">{column.comment}</span>}
      </li>
    ))} />
    <Section title={t("db.indexes")} rows={info.indexes.map(index => (
      <li key={index.name}><strong>{index.name}</strong>
        {index.primary && <span className="badge badge-secondary">{t("db.pk")}</span>}
        {index.unique && <span className="badge badge-secondary">{t("db.unique")}</span>}
        <code>{index.definition}</code>
      </li>
    ))} />
    <Section title={t("db.constraints")} rows={info.constraints.map(constraint => (
      <li key={constraint.name}><strong>{constraint.name}</strong>
        <span className="badge badge-secondary">{t(`db.constraint.${constraint.kind}`)}</span><code>{constraint.definition}</code>
      </li>
    ))} />
    <Section title={t("db.triggers")} rows={info.triggers.map(trigger => (
      <li key={trigger.name}><strong>{trigger.name}</strong>
        {!trigger.enabled && <span className="badge badge-secondary">{t("db.triggerOff")}</span>}<code>{trigger.definition}</code>
      </li>
    ))} />
  </div>;
}

function Section({ title, rows }: { title: string; rows: ReactNode[] }) {
  const t = useT();
  const id = useId();
  return <section aria-labelledby={id}>
    <h3 id={id}>{title}</h3>
    {rows.length ? <ul>{rows}</ul> : <p className="db-muted">{t("db.empty")}</p>}
  </section>;
}

function Ddl({ connectionId, location, blocked }: ObjectPanel) {
  const api = useApi();
  const t = useT();
  const { database, schema, object: { name, kind, signature } } = location;
  const load = useCallback(() => api.dbObjectDdl(connectionId, database, schema, name, kind, signature),
    [api, connectionId, database, schema, name, kind, signature]);
  const { state, retry } = useDbRequest(load, !blocked);
  if (blocked && state.status !== "ready") return blocked;
  if (state.status === "loading") return <DbLoading region="tab" />;
  if (state.status === "error") return <DbFailure error={state.error} retry={retry} />;

  const ddl = state.data;
  async function copy() {
    try {
      await navigator.clipboard.writeText(ddl);
      flash(t("db.copied"), { kind: "success" });
    } catch {
      flash(t("error.copyFailed"), { kind: "error" });
    }
  }

  // Keep DDL plain text until the shared SQL editor lands in DB-U2.
  return <div className="db-ddl">
    <button type="button" className="btn btn-outline btn-sm" onClick={() => void copy()}><Icon name="copy" size={14} />{t("db.copy")}</button>
    <pre tabIndex={0} aria-label={t("db.ddl")} translate="no">{ddl}</pre>
  </div>;
}
