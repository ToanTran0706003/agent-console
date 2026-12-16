import { useCallback, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { DbObject } from "../../bindings/DbObject";
import type { DbCatalog } from "../../bindings/DbCatalog";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useUi } from "../../state/ui";
import { composing } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { Menu } from "../../ui/Menu";
import { fold } from "../../next/settings/filter";
import { catalogFilter, groupIcons, groupObjects, objectKey, objectLabel, type DbCatalogHit, type GroupKind, type ObjectLocation } from "./catalog";
import { DbFailure, DbLoading, useDbRequest, type Load } from "./requests";
import "../files/files.css";

// PostgreSQL 18 quote_identifier: only unreserved keywords may stay unquoted (src/include/parser/kwlist.h).
const quotedKeywords = new Set("all analyse analyze and any array as asc asymmetric authorization between bigint binary bit boolean both case cast char character check coalesce collate collation column concurrently constraint create cross current_catalog current_date current_role current_schema current_time current_timestamp current_user dec decimal default deferrable desc distinct do else end except exists extract false fetch float for foreign freeze from full grant greatest group grouping having ilike in initially inner inout int integer intersect interval into is isnull join json json_array json_arrayagg json_exists json_object json_objectagg json_query json_scalar json_serialize json_table json_value lateral leading least left like limit localtime localtimestamp merge_action national natural nchar none normalize not notnull null nullif numeric offset on only or order out outer overlaps overlay placing position precision primary real references returning right row select session_user setof similar smallint some substring symmetric system_user table tablesample then time timestamp to trailing treat trim true union unique user using values varchar variadic verbose when where window with xmlattributes xmlconcat xmlelement xmlexists xmlforest xmlnamespaces xmlparse xmlpi xmlroot xmlserialize xmltable".split(" "));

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

/** The tree's header (S-VI-13): the open connection's name, then the engine word. The version is not known here (an accepted gap). */
export function TreeTitle({ name }: { name: string }) {
  const t = useT();
  return <span className="db-tree-title"><span className="db-ellipsis db-tree-name">{name}</span><span className="db-tree-engine">{t("db.engine")}</span></span>;
}

export function DbTree({ connectionId, title, filterField, filter, selected, onOpen, onDatabase, database, catalogs, onRefresh, recent, onQuery }: {
  connectionId: string; title: string; filterField: ReactNode; filter: string; selected: string | null; onOpen(location: ObjectLocation, pin?: boolean): void;
  onDatabase(name: string): void;
  database: string; catalogs: Record<string, Load<DbCatalog>>; onRefresh(database: string): void;
  recent: ObjectLocation[];
  onQuery(target: { database: string; schema: string; sql?: string; run?: boolean }): void;
}) {
  const api = useApi();
  const t = useT();
  const lang = useUi(s => s.language);
  const [open, setOpen] = useState(new Set<string>());
  const cache = useRef(new Map<string, Load<Node[]>>());
  const [entries, setEntries] = useState(cache.current);
  const [active, setActive] = useState<string>();
  const elements = useRef(new Map<string, HTMLDivElement>());
  const viewport = useRef<HTMLDivElement>(null);
  const pendingFocus = useRef<string | undefined>(undefined);
  const [view, setView] = useState({ top: 0, height: 280 });
  const [menu, setMenu] = useState<{ row: Row; anchor: HTMLElement; point?: { x: number; y: number } }>();
  const [copyFailed, setCopyFailed] = useState(false);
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
  const hits = useMemo(() => query && catalog?.status === "ready" ? catalogFilter(catalog.data, query, Infinity) : [], [query, catalog]);
  const rows = useMemo(() => query && catalog?.status === "ready" ? searchRows(hits.slice(0, 300))
    : root.state.status === "ready" ? treeRows(root.state.data, entries, open, query) : [], [query, catalog, hits, root.state, entries, open]);
  const stop = rows.some(row => row.node.id === active) ? active : rows[0]?.node.id;
  const positions = useMemo(() => {
    const counts = new Map<string | undefined, number>();
    const ordinal = rows.map(row => { const n = (counts.get(row.parent) ?? 0) + 1; counts.set(row.parent, n); return n; });
    return rows.map((row, i) => ({ size: counts.get(row.parent), position: ordinal[i] }));
  }, [rows]);
  const start = Math.max(0, Math.min(Math.floor(view.top / 28), Math.max(0, rows.length - 1)) - 10);
  const end = Math.min(rows.length, Math.ceil((view.top + view.height) / 28) + 10);
  const windowRows = rows.slice(start, Math.max(start + 1, end));
  const tabStop = windowRows.some(row => row.node.id === stop) ? stop : windowRows[0]?.node.id;
  useLayoutEffect(() => {
    const el = viewport.current!;
    const update = () => {
      // Reveal before changing the rendered window, which may otherwise unmount the focused row.
      if (el.contains(document.activeElement)) focus(active);
      setView(old => {
        const next = { top: el.scrollTop, height: el.clientHeight || 280 };
        return old.top === next.top && old.height === next.height ? old : next;
      });
    };
    update(); const observer = new ResizeObserver(update); observer.observe(el);
    return () => observer.disconnect();
  }, [rows, active]);
  useLayoutEffect(() => {
    viewport.current!.scrollTop = 0;
    pendingFocus.current = undefined;
    setView(old => old.top === 0 ? old : { ...old, top: 0 });
  }, [query]);
  useLayoutEffect(() => {
    if (!pendingFocus.current) return;
    const el = elements.current.get(pendingFocus.current);
    if (el) { el.focus({ preventScroll: true }); pendingFocus.current = undefined; }
  });
  function focus(id?: string) {
    const index = rows.findIndex(row => row.node.id === id);
    const el = viewport.current;
    if (index < 0 || !id || !el) return;
    pendingFocus.current = id;
    const height = el.clientHeight || 280;
    if (index * 28 < el.scrollTop) el.scrollTop = index * 28;
    else if ((index + 1) * 28 > el.scrollTop + height) el.scrollTop = (index + 1) * 28 - height;
    setView({ top: el.scrollTop, height }); setActive(id);
  }
  function refresh(target = database) {
    onRefresh(target); cache.current = new Map(); setEntries(cache.current); setOpen(new Set()); root.retry();
  }
  function context(row: Row, anchor: HTMLElement, point?: { x: number; y: number }) {
    anchor.focus(); setMenu({ row, anchor, point }); setCopyFailed(false);
  }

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
    if (event.key === "ContextMenu" || event.key === "F10" && event.shiftKey) {
      event.preventDefault(); context(row, event.currentTarget); return;
    }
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
    <div className="db-tree-header">
      <TreeTitle name={title} />
      <Tooltip content={t("db.catalog.refresh")}><button type="button" className="btn btn-ghost btn-icon-sm"
        aria-label={t("db.catalog.refresh")} onClick={() => refresh()}><Icon name="refresh" size={14} /></button></Tooltip>
    </div>
    <div className="db-tree-filter">{filterField}</div>
    {recent.length > 0 && <section className="db-recent" aria-label={t("db.tree.recent")}>
      <div className="label-xs">{t("db.tree.recent")}</div><div className="db-recent-list">
        {recent.map(location => <Tooltip key={objectKey(location, connectionId)} content={`${location.database} · ${location.schema}.${objectLabel(location.object)}`}>
          <button type="button" className="btn btn-ghost btn-sm db-recent-item" onClick={() => onOpen(location)}
            onDoubleClick={() => onOpen(location, true)}><Icon name="clock" size={12} /><span className="db-ellipsis">{location.schema}.{objectLabel(location.object)}</span></button>
        </Tooltip>)}
      </div>
    </section>}
    {copyFailed && <p className="fl-note" role="alert">{t("db.tree.copyFailed")}</p>}
    {catalog?.status === "loading" && <DbLoading region="tree" />}
    {catalog?.status === "error" && <DbFailure error={catalog.error} retry={() => onRefresh(database)} />}
    {catalog?.status === "ready" && catalog.data.truncated && <p className="fl-note" role="status">{t("db.catalog.truncated")}</p>}
    {hits.length > 300 && <p className="fl-note" role="status">{t("db.catalog.more", { count: hits.length - 300 })}</p>}
    {root.state.status === "loading" && catalog?.status !== "loading" && <DbLoading region="tree" />}
    {root.state.status === "error" && <DbFailure error={root.state.error} retry={root.retry} />}
    {rows.filter(row => row.opened).map(row => {
      const entry = entries.get(row.node.id);
      return entry?.status === "loading" ? <DbLoading key={row.node.id} region="tree" />
        : entry?.status === "error" && "children" in row.node ? <DbFailure key={row.node.id} error={entry.error} retry={() => { focus(row.node.id); load(row.node as Branch); }} /> : null;
    })}
    {rows.length === 0 && root.state.status === "ready" && catalog?.status !== "loading" && <p className="fl-note">{t(query ? "db.catalog.noMatches" : "db.empty")}</p>}
    <div ref={viewport} className="db-tree-viewport" onScroll={event => {
      const el = event.currentTarget;
      const first = Math.floor(el.scrollTop / 28);
      const last = Math.ceil((el.scrollTop + (el.clientHeight || 280)) / 28) - 1;
      const activeIndex = rows.findIndex(row => row.node.id === active);
      if (el.contains(document.activeElement) && (activeIndex < first || activeIndex > last)) {
        pendingFocus.current = rows[Math.max(0, Math.min(rows.length - 1, activeIndex < first ? first : last))]?.node.id;
      }
      setView({ top: el.scrollTop, height: el.clientHeight || 280 });
    }}>
    <div className="fl-tree db-virtual-tree" role="tree" aria-label={t("db.tree")} style={{ height: rows.length * 28 }}>
      {windowRows.map((row, offset) => {
        const index = start + offset;
        const { node, depth, opened } = row;
        const leaf = "location" in node;
        const name = leaf ? node.column ? `${node.column.name} · ${node.column.type_name}` : objectLabel(node.location.object) : node.group
          ? t("db.group", { kind: t(`db.kind.${node.group.kind}`), count: node.group.count }) : node.name;
        const count = leaf ? node.location.object.row_estimate : null;
        return (
          <div key={node.id} role="presentation" className={row.divider ? "db-system-start" : undefined}
            style={{ position: "absolute", top: index * 28, height: 28, width: "100%" }}>
            <Tooltip content={name}>
              <div role="treeitem" aria-level={depth} aria-expanded={opened} aria-label={name}
                aria-setsize={positions[index]?.size} aria-posinset={positions[index]?.position}
                aria-selected={leaf ? selected === node.id : undefined}
                ref={el => { if (el) elements.current.set(node.id, el); else elements.current.delete(node.id); }}
                tabIndex={node.id === tabStop ? 0 : -1}
                className={`fl-row${selected === node.id ? " on" : ""}`}
                style={{ paddingLeft: `${8 + (depth - 1) * 12}px` }}
                onFocus={() => setActive(node.id)} onKeyDown={event => onKeyDown(event, row, index)}
                onClick={event => { event.currentTarget.focus(); activate(row); }}
                onDoubleClick={() => { if (leaf) onOpen(node.location, true); }}
                onContextMenu={event => { event.preventDefault(); context(row, event.currentTarget, { x: event.clientX, y: event.clientY }); }}>
                {opened === undefined ? <span className="fl-gap" aria-hidden="true" /> : <Icon name={opened ? "chevd" : "chevr"} size={12} />}
                <Icon name={node.icon} size={14} strokeWidth={1.5} />
                <span className="fl-name">{name}</span>
                {count !== null && <span className="db-row-estimate">{compact[lang].format(count)}</span>}
              </div>
            </Tooltip>
          </div>
        );
      })}
    </div>
    </div>
    {menu && (() => {
      const node = menu.row.node;
      const location = "location" in node ? node.location : undefined;
      const path: string[] = location ? [location.database, location.schema] : JSON.parse(node.id).slice("catalogRoutine" in node && node.catalogRoutine ? 1 : 0);
      const target = { database: path[0]!, schema: path[1] ?? "public" };
      const relation = location && ["table", "partitioned_table", "foreign_table", "view", "materialized_view"].includes(location.object.kind);
      const quote = (name: string) => `"${name.replaceAll('"', '""')}"`;
      const identifier = (name: string) => /^[a-z_][a-z0-9_$]*$/.test(name) && !quotedKeywords.has(name) ? name : quote(name);
      return <Menu anchor={menu.anchor} point={menu.point} label={t("db.tree.menu")} onClose={() => setMenu(undefined)} items={[
        { kind: "item", label: t("db.tree.select100"), icon: "play", disabled: !relation,
          description: relation ? undefined : t("db.tree.relationOnly"), onSelect: () => {
            if (relation && location) onQuery({ ...target, sql: `SELECT * FROM ${quote(location.schema)}.${quote(location.object.name)} LIMIT 100;`, run: true });
          } },
        { kind: "item", label: t("db.tree.copyName"), icon: "copy", onSelect: () => {
          const name = location ? `${identifier(location.schema)}.${identifier(location.object.name)}` : path.map(identifier).join(".");
          void Promise.resolve().then(() => navigator.clipboard.writeText(name)).catch(() => setCopyFailed(true));
        } },
        { kind: "item", label: t("db.tree.newHere"), icon: "plus", onSelect: () => onQuery(target) },
        { kind: "item", label: t("db.tree.refresh"), icon: "refresh", onSelect: () => refresh(target.database) },
      ]} />;
    })()}
  </>;
}
