import { useCallback, useRef, useState, type KeyboardEvent } from "react";
import type { DbObject } from "../../bindings/DbObject";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useUi } from "../../state/ui";
import { composing } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { fold } from "../settings/filter";
import { groupIcons, groupObjects, objectKey, objectLabel, type GroupKind, type ObjectLocation } from "./catalog";
import { DbFailure, DbLoading, useDbRequest, type Load } from "./requests";
import "../files/files.css";

type Leaf = { id: string; location: ObjectLocation; icon: IconName };
type Branch = {
  id: string; name: string; database: string; icon: IconName; system?: boolean; group?: { kind: GroupKind; count: number };
  children: Node[] | (() => Promise<Node[]>);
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

export function DbTree({ connectionId, filter, selected, onOpen, onDatabase, onSchemas, onObjects }: {
  connectionId: string; filter: string; selected: string | null; onOpen(location: ObjectLocation): void;
  onDatabase(name: string): void;
  onSchemas(id: string, database: string, schemas: string[]): void;
  onObjects(id: string, database: string, schema: string, objects: DbObject[]): void;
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
        onSchemas(connectionId, database, schemas.map(schema => schema.name));
        return [...schemas].sort((a, b) => Number(a.system) - Number(b.system)).map(({ name: schema, system }) => ({
          id: JSON.stringify([database, schema]), name: schema, database, system, icon: "folder" as const,
          children: async () => {
            const objects = await api.dbObjects(connectionId, database, schema);
            onObjects(connectionId, database, schema, objects);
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
  }, [api, connectionId, onSchemas, onObjects]);
  const root = useDbRequest(loadDatabases);
  const query = fold(filter.trim());
  const rows = root.state.status === "ready" ? treeRows(root.state.data, entries, open, query) : [];
  const stop = rows.some(row => row.node.id === active) ? active : rows[0]?.node.id;

  function load(node: Branch) {
    if (typeof node.children !== "function" || cache.current.get(node.id)?.status === "loading") return;
    const publish = (entry: Load<Node[]>) => {
      cache.current = new Map(cache.current).set(node.id, entry);
      setEntries(cache.current);
    };
    publish({ status: "loading" });
    void node.children().then(data => publish({ status: "ready", data }), error => publish({ status: "error", error }));
  }

  function activate({ node, opened }: Row) {
    onDatabase("location" in node ? node.location.database : node.database);
    if ("location" in node) {
      onOpen(node.location);
      return;
    }
    if (query) return;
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

  if (root.state.status === "loading") return <DbLoading region="tree" />;
  if (root.state.status === "error") return <DbFailure error={root.state.error} retry={root.retry} />;
  return <>
    <div className="fl-tree" role="tree" aria-label={t("db.tree")}>
      {rows.map((row, index) => {
        const { node, depth, opened } = row;
        const leaf = "location" in node;
        const name = leaf ? objectLabel(node.location.object) : node.group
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
                {leaf ? <span className="fl-gap" aria-hidden="true" /> : <Icon name={opened ? "chevd" : "chevr"} size={12} />}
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
    {rows.length === 0 && <p className="fl-note">{t(query ? "db.noMatches" : "db.empty")}</p>}
  </>;
}
