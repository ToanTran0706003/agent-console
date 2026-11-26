import type { DbConnection } from "../../../bindings/DbConnection";
import type { DbCatalog } from "../../../bindings/DbCatalog";
import type { Api } from "../../../ipc/api";
import type { Load } from "../requests";
import type { AskInput } from "./askMessage";
import { useRef, useState } from "react";
import { t as tOutside, useT } from "../../../i18n";
import { useUi } from "../../../state/ui";
import { useUnsent } from "../../../state/unsent";
import { Menu } from "../../../ui/Menu";
import { Modal } from "../../../ui/Modal";
import { Icon } from "../../../ui/Icon";
import { flash } from "../../../ui/flash";
import { DbFailure, DbLoading } from "../requests";
import { useDbWorkspace } from "../../../state/dbWorkspace";
import { askMessage, type AskKind } from "./askMessage";
import { SessionPicker } from "./SessionPicker";
import { PostgreSQL } from "@codemirror/lang-sql";
import { schemaMarkdown } from "../catalog";
import { resetters } from "../../../state/registry";

export type AskAgentProps = { connection: DbConnection; database: string; sql: string; error?: AskInput["error"]; errorSql?: string;
  plan?: AskInput["plan"]; catalog?: Load<DbCatalog>; onCatalogRefresh?(): void; disabled?: boolean };
const origins = new Map<string, { connectionId: string; database: string }>();
resetters.push(() => origins.clear());

export function schemaForSql(catalog: DbCatalog, sql: string): string {
  const tables = catalog.schemas.flatMap(schema => schema.relations.map(relation => ({ schema: schema.name, relation })));
  const focused = new Set<typeof tables[number]>();
  const identifierAt = (from: number) => /^(?:"(?:[^"]|"")*"|[\p{L}_][\p{L}\p{N}_$]*)(?:\s*\.\s*(?:"(?:[^"]|"")*"|[\p{L}_][\p{L}\p{N}_$]*))*/u.exec(sql.slice(from))?.[0] ?? "";
  const namesOf = (identifier: string) => [...identifier.matchAll(/"(?:[^"]|"")*"|[\p{L}_][\p{L}\p{N}_$]*/gu)]
    .map(([name]) => name.startsWith('"') ? name.slice(1, -1).replaceAll('""', '"') : name.toLowerCase());
  const pending = [{ node: PostgreSQL.language.parser.parse(sql).topNode, ctes: new Set<string>(), relationGroup: false }];
  while (pending.length) {
    const { node: parent, ctes: inherited, relationGroup } = pending.pop()!;
    let from = relationGroup; let expecting = relationGroup; let relationKind = relationGroup ? "FROM" : "";
    const ctes = new Set(inherited); const bodies = new Map<number, Set<string>>();
    const children: (typeof parent)[] = [];
    for (let child = parent.firstChild; child; child = child.nextSibling)
      if (!["LineComment", "BlockComment"].includes(child.name)) children.push(child);
    const keywordOf = (index: number) => children[index]?.name === "Keyword" ? sql.slice(children[index]!.from, children[index]!.to).toUpperCase() : "";
    const queryScope = children.some((_, index) => ["SELECT", "UPDATE", "DELETE"].includes(keywordOf(index)));
    const usingRelations = children.some((_, index) => ["DELETE", "MERGE"].includes(keywordOf(index)));
    let index = children.findIndex((_, index) => keywordOf(index) === "WITH");
    if (index >= 0) {
      index++; const recursive = keywordOf(index) === "RECURSIVE"; if (recursive) index++;
      while (children[index] && ["Identifier", "QuotedIdentifier"].includes(children[index]!.name)) {
        const aliasNode = children[index]!; const identifier = identifierAt(aliasNode.from); const alias = namesOf(identifier)[0]!;
        while (children[index] && children[index]!.from < aliasNode.from + identifier.length) index++;
        if (children[index]?.name === "Parens") index++; // optional CTE column names
        if (keywordOf(index++) !== "AS") break;
        while (["NOT", "MATERIALIZED"].includes(keywordOf(index))) index++;
        const body = children[index++]; if (body?.name !== "Parens") break;
        const visible = new Set(ctes); if (recursive) visible.add(alias);
        bodies.set(body.from, visible); ctes.add(alias);
        if (sql.slice(children[index]?.from, children[index]?.to) !== ",") break;
        index++;
      }
      if (recursive) for (const visible of bodies.values()) for (const alias of ctes) visible.add(alias);
    }
    for (let node = parent.firstChild; node; node = node.nextSibling) {
      if (node.name === "LineComment" || node.name === "BlockComment") continue;
      if (node.firstChild && node.name !== "CompositeIdentifier") pending.push({ node, ctes: bodies.get(node.from) ?? ctes,
        relationGroup: expecting && node.name === "Parens" });
      const value = sql.slice(node.from, node.to);
      const keyword = node.name === "Keyword" ? value.toUpperCase() : "";
      if (value === "(" || (keyword === "FROM" && !queryScope) || (keyword === "USING" && !usingRelations)) continue;
      if (["FROM", "JOIN", "UPDATE", "INTO", "TABLE", "REFERENCES", "USING"].includes(keyword)) {
        expecting = true; relationKind = keyword; if (keyword === "FROM") from = true; continue;
      }
      if (["WHERE", "GROUP", "HAVING", "ORDER", "LIMIT", "OFFSET", "RETURNING", "SET", "VALUES", "UNION", "EXCEPT", "INTERSECT", "WINDOW"].includes(keyword)) { from = false; expecting = false; }
      if (from && value === ",") { expecting = true; continue; }
      if (!expecting || ["ONLY", "LATERAL", "IF", "NOT", "EXISTS"].includes(keyword)) continue;
      expecting = false;
      if (!["CompositeIdentifier", "Identifier", "QuotedIdentifier"].includes(node.name)) continue;
      // The editor parser splits doubled quotes into adjacent nodes; read the complete SQL identifier here.
      const identifier = identifierAt(node.from); const parts = namesOf(identifier);
      if ((parts.length === 1 && ctes.has(parts[0]!)) || (["FROM", "JOIN", "USING"].includes(relationKind) && /^\s*\(/.test(sql.slice(node.from + identifier.length)))) continue;
      for (const table of tables) if (parts.at(-1) === table.relation.name && (parts.length === 1 || parts.at(-2) === table.schema)) focused.add(table);
    }
  }
  const selected = new Set(focused);
  const byName = new Map(tables.map(table => [JSON.stringify([table.schema, table.relation.name]), table]));
  for (const table of tables) for (const foreign of table.relation.foreign_keys) {
    const target = byName.get(JSON.stringify([foreign.ref_schema, foreign.ref_table]));
    if (target && focused.has(table)) selected.add(target);
    if (target && focused.has(target)) selected.add(table);
  }
  const selectedRelations = new Set([...selected].map(table => table.relation));
  return schemaMarkdown({ ...catalog, schemas: catalog.schemas.map(schema => ({ ...schema, functions: [],
    relations: schema.relations.filter(relation => selectedRelations.has(relation)),
  })) }, [...focused].map(table => table.schema + "." + table.relation.name));
}

export function AskAgentMenu({ connection, database, sql, error, errorSql, plan, catalog, onCatalogRefresh, disabled }: AskAgentProps) {
  const t = useT(); const anchor = useRef<HTMLButtonElement>(null);
  const [menu, setMenu] = useState(false); const [kind, setKind] = useState<AskKind>();
  const [description, setDescription] = useState(""); const [choosing, setChoosing] = useState(false);
  const language = useUi(state => state.language);
  const close = () => { setKind(undefined); setChoosing(false); setDescription(""); };
  function choose(id: string) {
    if (!kind || catalog?.status !== "ready") return;
    const query = kind === "fix" ? errorSql ?? sql : sql;
    const schema = kind === "write" ? schemaMarkdown(catalog.data, []) : schemaForSql(catalog.data, query);
    const message = askMessage(kind, { sql: query, description, error, plan, schema,
      environment: connection.environment, readOnly: !connection.write_enabled, language });
    const drafts = useUnsent.getState(); const before = drafts.bySession[id]?.text ?? "";
    drafts.set(id, { text: before ? before + "\n\n" + message : message });
    origins.set(id, { connectionId: connection.id, database });
    close(); useUi.getState().openSession(id);
    requestAnimationFrame(() => {
      if (useUi.getState().view === "chat" && useUi.getState().currentSessionId === id)
        document.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
    });
  }
  return <>
    <button type="button" className="btn btn-ghost btn-sm" ref={anchor} disabled={disabled} aria-haspopup="menu" aria-expanded={menu}
      onClick={() => setMenu(!menu)}>{t("db.ask.title")}<Icon name="chevd" size={12} /></button>
    {menu && <Menu anchor={anchor.current ?? undefined} label={t("db.ask.title")} onClose={() => setMenu(false)} items={[
      { kind: "item", label: t("db.ask.explain"), disabled: !sql.trim(), description: !sql.trim() ? t("db.ask.explainUnavailable") : undefined, onSelect: () => setKind("explain") },
      { kind: "item", label: t("db.ask.fix"), disabled: !error, description: !error ? t("db.ask.fixUnavailable") : undefined, onSelect: () => setKind("fix") },
      { kind: "item", label: t("db.ask.write"), onSelect: () => setKind("write") },
    ]} />}
    {kind === "write" && !choosing ? <Modal title={t("db.ask.write")} size="form" description={t("db.ask.notice")} onClose={close} closeLabel={t("common.close")}
      footer={<button type="button" className="btn btn-primary btn-sm" disabled={!description.trim()} onClick={() => setChoosing(true)}>{t("db.ask.choose")}</button>}>
      <label className="db-conn-field">{t("db.ask.description")}<textarea className="textarea" rows={5} aria-label={t("db.ask.description")} placeholder={t("db.ask.descriptionHint")}
        value={description} onChange={event => setDescription(event.target.value)} /></label>
    </Modal> : kind && <SessionPicker onClose={close} onPick={choose} disabled={catalog?.status !== "ready"}>
      {!catalog || catalog.status === "loading" ? <DbLoading region="tab" /> : catalog.status === "error"
        ? <DbFailure error={catalog.error} retry={() => onCatalogRefresh?.()} />
        : catalog.data.truncated ? <p role="status" className="db-muted">{t("db.ask.truncated")}</p> : null}
    </SessionPicker>}
  </>;
}

export async function openSqlFromReply(api: Api, sessionId: string | undefined, sql: string): Promise<void> {
  const connections = await api.dbConnectionsList();
  const state = useDbWorkspace.getState(); state.initialize(connections);
  const workspace = useDbWorkspace.getState().workspace;
  const origin = sessionId ? origins.get(sessionId) : undefined;
  const connection = connections.find(item => item.id === origin?.connectionId)
    ?? connections.find(item => item.id === workspace.currentConnectionId) ?? connections[0];
  if (connection) {
    const database = origin?.connectionId === connection.id ? origin.database : workspace.selectedDatabase[connection.id] ?? connection.database;
    const id = crypto.randomUUID();
    useDbWorkspace.getState().update(current => ({ ...current, currentConnectionId: connection.id,
      selectedDatabase: { ...current.selectedDatabase, [connection.id]: database }, activeTabId: id,
      tabs: [...current.tabs, { kind: "query", id, connectionId: connection.id, database,
        number: Math.max(0, ...current.tabs.map(tab => tab.kind === "query" ? tab.number : 0)) + 1, sql }],
    }));
  } else flash(tOutside("db.ask.noConnection"));
  useUi.getState().setView("db");
}
