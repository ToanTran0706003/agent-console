import { useCallback, useRef, useState, type KeyboardEvent } from "react";
import type { DbObject } from "../../bindings/DbObject";
import type { DbCatalog } from "../../bindings/DbCatalog";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useUi } from "../../state/ui";
import { composing } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { fold } from "../settings/filter";
import { catalogFilter, groupIcons, groupObjects, objectKey, objectLabel, type DbCatalogHit, type GroupKind, type ObjectLocation } from "./catalog";
import { DbFailure, DbLoading, useDbRequest, type Load } from "./requests";
import "../files/files.css";

type Leaf = { id: string; location: ObjectLocation; icon: IconName; column?: { name: string; type_name: string } };
type Branch = {
  id: string; name: string; database: string; icon: IconName; system?: boolean; group?: { kind: GroupKind; count: number };
  children: Node[] | (() => Promise<Node[]>); catalogRoutine?: boolean;
};
type Node = Branch | Leaf;
type Row = { node: Node; depth: number; parent?: string; opened?: boolean; firstChild?: string; divider?: boolean };

const compact = Object.fromEntries(Object.entries(locales).map(([lang, locale]) => [
  lang, new Intl.NumberFormat(locale, { notation: "compact", maximumFractionDigits: 1 }),
])) as Record<keyof typeof locales, Intl.NumberFormat>;

function treeRows(nodes: Node[], entries: Map<string, Load<Node[]>>, open: Set<string>, filter: string): Row[] {
  const rows: Row[] = [];
  function visit(siblings: Node[], depth: number, parent?: string): boolean {
    let divider = false;
    const start = rows.length;
    for (const node of siblings) {
      if ("location" in node) {
        if (!filter || fold(node.location.object.name).includes(filter)) rows.push({ node, depth, parent });
        continue;
      }
      const entry = entries.get(node.id);
      const children = Array.isArray(node.children) ? node.children : entry?.status === "ready" ? entry.data : [];
      const row: Row = { node, depth, parent, opened: Boolean(filter) || open.has(node.id) };
      const index = rows.push(row) - 1;
      const hasMatch = row.opened && visit(children, depth + 1, node.id);
      if (filter && !hasMatch) {
        rows.pop();
        continue;
      }
      row.firstChild = hasMatch ? rows[index + 1]?.node.id : undefined;
      row.divider = node.system && !divider;
      divider ||= Boolean(node.system);
    }
    return rows.length > start;
  }
  visit(nodes, 1);
  return rows;
}

export function DbTree({ connectionId, filter, selected, onOpen, onDatabase, database, catalogs, onRefresh }: {
  connectionId: string; filter: string; selected: string | null; onOpen(location: ObjectLocation): void;
  onDatabase(name: string): void;
  database: string; catalogs: Record<string, Load<DbCatalog>>; onRefresh(database: string): void;
}) {
  const api = useApi();
  const t = useT();
  const lang = useUi(s => s.language);
  const [open, setOpen] = useState(new Set<string>());
  const cache = useRef(new Map<string, Load<Node[]>>());
  const [entries, setEntries] = useState(cache.current);
  const [active, setActive] = useState<string>();
  const elements = useRef(new Map<string, HTMLDivElement>());
  const loadDatabases = useCallback(async (): Promise<Node[]> => {
    const databases = await api.dbDatabases(connectionId);
    return databases.map(database => ({
      id: JSON.stringify([database]), name: database, database, icon: "database",
      children: async () => {
        const schemas = await api.dbSchemas(connectionId, database);
        return [...schemas].sort((a, b) => Number(a.system) - Number(b.system)).map(({ name: schema, system }) => ({
          id: JSON.stringify([database, schema]), name: schema, database, system, icon: "folder" as const,
          children: async () => {
            const objects = await api.dbObjects(connectionId, database, schema);
            return groupObjects(objects).map(({ kind, objects }) => ({
              id: JSON.stringify([database, schema, kind]), name: kind, database, icon: groupIcons[kind],
              group: { kind, count: objects.length },
              children: objects.map(object => {
                const location = { database, schema, object };
                return { id: objectKey(location, connectionId), icon: groupIcons[kind], location };
              }),
            }));
          },
        }));
      },
    }));
  }, [api, connectionId]);
  const root = useDbRequest(loadDatabases);
  const query = fold(filter.trim());
  const catalog = catalogs[JSON.stringify([connectionId, database])];
  const hits = query && catalog?.status === "ready" ? catalogFilter(catalog.data, query, Infinity) : [];
  const rows = query && catalog?.status === "ready" ? searchRows(hits.slice(0, 300))
    : root.state.status === "ready" ? treeRows(root.state.data, entries, open, query) : [];
  const stop = rows.some(row => row.node.id === active) ? active : rows[0]?.node.id;

  function searchRows(hits: DbCatalogHit[]): Row[] {
    const found: Row[] = [];
    const indexed = new Map<string, Row>();
    const counts = new Map<string, Map<GroupKind, number>>();
    function add(node: Node, depth: number, parent?: string, opened?: boolean) {
      const existing = indexed.get(node.id);
      if (existing) { if (opened !== undefined) existing.opened = opened; return; }
      const row = { node, depth, parent, opened };
      indexed.set(node.id, row);
      found.push(row);
      const ancestor = parent && indexed.get(parent);
      if (ancestor && !ancestor.firstChild) ancestor.firstChild = node.id;
    }
    const dbId = JSON.stringify([database]);
    for (const hit of hits) {
      add({ id: dbId, name: database, database, icon: "database", children: [] }, 1, undefined, true);
      const schemaId = JSON.stringify([database, hit.schema]);
      add({ id: schemaId, name: hit.schema, database, icon: "folder", children: [] }, 2, dbId, true);
      if (!hit.relation && hit.function === undefined) continue;
      const object: DbObject = hit.relation ? { name: hit.relation.name, kind: hit.relation.kind, signature: null, row_estimate: null }
        : { name: hit.function!, kind: "function", signature: null, row_estimate: null };
      const group = groupObjects([object])[0]!;
      const groupId = JSON.stringify([database, hit.schema, group.kind]);
      if (!counts.has(hit.schema)) {
        const schema = catalog?.status === "ready" ? catalog.data.schemas.find(schema => schema.name === hit.schema) : undefined;
        const groups = groupObjects((schema?.relations ?? []).map(relation => ({ name: relation.name, kind: relation.kind, signature: null, row_estimate: null })));
        counts.set(hit.schema, new Map([...groups.map(item => [item.kind, item.objects.length] as const), ["function", schema?.functions.length ?? 0]]));
      }
      const count = counts.get(hit.schema)!.get(group.kind) ?? 0;
      add({ id: groupId, name: group.kind, database, icon: groupIcons[group.kind], group: { kind: group.kind, count }, children: [] }, 3, schemaId, true);
      const location = { database, schema: hit.schema, object };
      const id = objectKey(location, connectionId);
      if (hit.function !== undefined) {
        const loaded = entries.get(schemaId);
        const siblings = loaded?.status === "ready" ? loaded.data.flatMap(node => "children" in node && Array.isArray(node.children) ? node.children : []) : [];
        const overloads = siblings.filter(node => "location" in node && node.location.object.name === hit.function &&
          (node.location.object.kind === "function" || node.location.object.kind === "aggregate"));
        if (overloads.length) for (const overload of overloads) add(overload, 4, groupId);
        else {
          const node: Branch = { id, name: hit.function, database, icon: "code", catalogRoutine: true, children: async () => {
            const objects = await api.dbObjects(connectionId, database, hit.schema);
            return objects.filter(object => (object.kind === "function" || object.kind === "aggregate") && object.name === hit.function).map(object => {
              const location = { database, schema: hit.schema, object };
              return { id: objectKey(location, connectionId), location, icon: "code" as const };
            });
          } };
          const expanded = open.has(id);
          add(node, 4, groupId, expanded);
          const entry = entries.get(id);
          if (expanded && entry?.status === "ready") for (const child of entry.data) add(child, 5, id);
        }
      } else {
        add({ id, location, icon: groupIcons[group.kind] }, 4, groupId, hit.column ? true : undefined);
        if (hit.column) add({ id: JSON.stringify([id, hit.column.name]), location, column: hit.column, icon: "code" }, 5, id);
      }
    }
    return found;
  }

  function load(node: Branch) {
    if (typeof node.children !== "function" || cache.current.get(node.id)?.status === "loading") return;
    const pending: Load<Node[]> = { status: "loading" };
    cache.current = new Map(cache.current).set(node.id, pending);
    setEntries(cache.current);
    const publish = (entry: Load<Node[]>) => {
      if (cache.current.get(node.id) !== pending) return;
      cache.current = new Map(cache.current).set(node.id, entry);
      setEntries(cache.current);
    };
    void node.children().then(data => publish({ status: "ready", data }), error => publish({ status: "error", error }));
  }

  function activate({ node, opened }: Row) {
    onDatabase("location" in node ? node.location.database : node.database);
    if ("location" in node) {
      onOpen(node.location);
      return;
    }
    if (query && !node.catalogRoutine) return;
    setOpen(current => {
      const next = new Set(current);
      if (opened) next.delete(node.id);
      else next.add(node.id);
      return next;
    });
    if (!opened && !cache.current.has(node.id)) load(node);
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>, row: Row, index: number) {
    if (event.target !== event.currentTarget || event.ctrlKey || event.altKey || event.metaKey || composing(event)) return;
    const focus = (id?: string) => { if (id) elements.current.get(id)?.focus(); };
    switch (event.key) {
      case "ArrowDown": focus(rows[index + 1]?.node.id); break;
      case "ArrowUp": focus(rows[index - 1]?.node.id); break;
      case "Home": focus(rows[0]?.node.id); break;
      case "End": focus(rows.at(-1)?.node.id); break;
      case "ArrowRight":
        if (row.opened === false) activate(row);
        else focus(row.firstChild);
        break;
      case "ArrowLeft":
        if (row.opened && !query) activate(row);
        else focus(row.parent);
        break;
      case "Enter":
      case " ": activate(row); break;
      default: return;
    }
    event.preventDefault();
  }

  return <>
    <div className="db-table-meta">
      <button type="button" className="btn btn-ghost btn-sm" onClick={() => {
        onRefresh(database);
        cache.current = new Map(); setEntries(cache.current); setOpen(new Set()); root.retry();
      }}><Icon name="refresh" size={14} />{t("db.catalog.refresh")}</button>
    </div>
    {catalog?.status === "loading" && <DbLoading region="tree" />}
    {catalog?.status === "error" && <DbFailure error={catalog.error} retry={() => onRefresh(database)} />}
    {catalog?.status === "ready" && catalog.data.truncated && <p className="fl-note" role="status">{t("db.catalog.truncated")}</p>}
    {hits.length > 300 && <p className="fl-note" role="status">{t("db.catalog.more", { count: hits.length - 300 })}</p>}
    {root.state.status === "loading" && catalog?.status !== "loading" && <DbLoading region="tree" />}
    {root.state.status === "error" && <DbFailure error={root.state.error} retry={root.retry} />}
    <div className="fl-tree" role="tree" aria-label={t("db.tree")}>
      {rows.map((row, index) => {
        const { node, depth, opened } = row;
        const leaf = "location" in node;
        const name = leaf ? node.column ? `${node.column.name} · ${node.column.type_name}` : objectLabel(node.location.object) : node.group
          ? t("db.group", { kind: t(`db.kind.${node.group.kind}`), count: node.group.count }) : node.name;
        const count = leaf ? node.location.object.row_estimate : null;
        const entry = opened ? entries.get(node.id) : undefined;
        return (
          <div key={node.id} role="presentation" className={row.divider ? "db-system-start" : undefined}>
            <Tooltip content={name}>
              <div role="treeitem" aria-level={depth} aria-expanded={opened} aria-label={name}
                aria-selected={leaf ? selected === node.id : undefined}
                ref={el => { if (el) elements.current.set(node.id, el); else elements.current.delete(node.id); }}
                tabIndex={node.id === stop ? 0 : -1}
                className={`fl-row${selected === node.id ? " on" : ""}`}
                style={{ paddingLeft: `${8 + (depth - 1) * 12}px` }}
                onFocus={() => setActive(node.id)} onKeyDown={event => onKeyDown(event, row, index)}
                onClick={event => { event.currentTarget.focus(); activate(row); }}>
                {opened === undefined ? <span className="fl-gap" aria-hidden="true" /> : <Icon name={opened ? "chevd" : "chevr"} size={12} />}
                <Icon name={node.icon} size={14} strokeWidth={1.5} />
                <span className="fl-name">{name}</span>
                {count !== null && <span className="db-row-estimate">{compact[lang].format(count)}</span>}
              </div>
            </Tooltip>
            {entry?.status === "loading" && <DbLoading region="tree" />}
            {entry?.status === "error" && !leaf && <div className="db-node-error" style={{ marginInlineStart: depth * 12 }}>
              <DbFailure error={entry.error} retry={() => {
                elements.current.get(node.id)?.focus();
                load(node);
              }} />
            </div>}
          </div>
        );
      })}
    </div>
    {rows.length === 0 && root.state.status === "ready" && catalog?.status !== "loading" && <p className="fl-note">{t(query ? "db.catalog.noMatches" : "db.empty")}</p>}
  </>;
}
