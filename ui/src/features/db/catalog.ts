import type { DbObject } from "../../bindings/DbObject";
import type { DbCatalog } from "../../bindings/DbCatalog";
import type { DbCatalogColumn } from "../../bindings/DbCatalogColumn";
import type { DbCatalogRelation } from "../../bindings/DbCatalogRelation";
import type { DbObjectKind } from "../../bindings/DbObjectKind";
import type { IconName } from "../../ui/Icon";
import { useCallback, useEffect, useRef, useState } from "react";
import { useApi } from "../../ipc/context";
import { fold } from "../../next/settings/filter";
import type { Load } from "./requests";

export type ObjectLocation = { database: string; schema: string; object: DbObject };
export type QueryCatalog = {
  defaultSchema?: string;
  schemas: string[];
  tables: { schema: string; name: string; columns?: (string | Pick<DbCatalogColumn, "name" | "type_name">)[] }[];
  functions?: { schema: string; name: string }[];
};

const groups = {
  table: "table", partitioned_table: "table", foreign_table: "table",
  view: "view", materialized_view: "materialized_view", function: "function",
  aggregate: "function", procedure: "procedure", sequence: "sequence",
} as const satisfies Record<DbObjectKind, string>;
export type GroupKind = typeof groups[DbObjectKind];

export const groupIcons = {
  table: "grid", view: "eye", materialized_view: "layers", function: "code", procedure: "terminal", sequence: "activity",
} as const satisfies Record<GroupKind, IconName>;

export function groupObjects(objects: DbObject[]) {
  const grouped: Record<GroupKind, DbObject[]> = {
    table: [], view: [], materialized_view: [], function: [], procedure: [], sequence: [],
  };
  for (const object of objects) grouped[groups[object.kind]].push(object);
  return (Object.keys(grouped) as GroupKind[]).map(kind => ({ kind, objects: grouped[kind] })).filter(group => group.objects.length);
}

export function hasStructure(kind: DbObjectKind) {
  return ["table", "view", "materialized_view"].includes(groups[kind]);
}

export function objectLabel(object: DbObject) {
  return object.signature === null ? object.name : `${object.name}(${object.signature})`;
}

export function objectKey({ database, schema, object }: ObjectLocation, connectionId: string) {
  return JSON.stringify([connectionId, database, schema, object.kind, object.name, object.signature]);
}

export function dataTabId(id: string) {
  return `data:${id}`;
}

export type DbCatalogHit = { schema: string; relation?: DbCatalogRelation; column?: DbCatalogColumn; function?: string };

export function catalogFilter(catalog: DbCatalog, query: string, limit = 300): DbCatalogHit[] {
  const text = fold(query.trim());
  const hits: DbCatalogHit[] = [];
  if (!text || limit <= 0) return hits;
  for (const schema of catalog.schemas) {
    if (fold(schema.name).includes(text)) hits.push({ schema: schema.name });
    if (hits.length >= limit) return hits;
    for (const relation of schema.relations) {
      const path = schema.name + "." + relation.name;
      if (fold(path).includes(text)) hits.push({ schema: schema.name, relation });
      else for (const column of relation.columns) {
        if (fold(path + "." + column.name).includes(text)) hits.push({ schema: schema.name, relation, column });
        if (hits.length >= limit) return hits;
      }
      if (hits.length >= limit) return hits;
    }
    for (const name of schema.functions) {
      if (fold(schema.name + "." + name).includes(text)) hits.push({ schema: schema.name, function: name });
      if (hits.length >= limit) return hits;
    }
  }
  return hits;
}

export function schemaMarkdown(catalog: DbCatalog, focus: string[], maxChars = 8000): string {
  const tables = catalog.schemas.flatMap(schema => schema.relations.map(relation => ({ schema: schema.name, relation })));
  const byName = new Map(tables.map(table => [JSON.stringify([table.schema, table.relation.name]), table]));
  const ordered = new Set<typeof tables[number]>();
  for (const name of focus) for (const table of tables) {
    if (table.schema + "." + table.relation.name === name || table.relation.name === name) ordered.add(table);
  }
  const focused = new Set(ordered);
  for (const table of focused) for (const fk of table.relation.foreign_keys) {
    const neighbour = byName.get(JSON.stringify([fk.ref_schema, fk.ref_table]));
    if (neighbour) ordered.add(neighbour);
  }
  for (const table of tables) if (table.relation.foreign_keys.some(fk => {
    const target = byName.get(JSON.stringify([fk.ref_schema, fk.ref_table]));
    return target && focused.has(target);
  })) ordered.add(table);
  for (const table of tables) ordered.add(table);
  const quote = (name: string) => '"' + name.replaceAll('"', '""') + '"';
  const limit = Math.max(0, Math.floor(maxChars));
  let output = "";
  // Indented code keeps arbitrary identifier newlines/backticks inside metadata, with no open fence at the cap.
  const line = (text: string) => { output += ("    " + text.replace(/\r\n?|\n/g, "\n    ") + "\n").slice(0, Math.max(0, limit - output.length)); };
  for (const { schema, relation } of ordered) {
    if (output.length >= limit) break;
    line(relation.kind.replaceAll("_", " ").toUpperCase() + " " + quote(schema) + "." + quote(relation.name));
    for (const column of relation.columns) {
      if (output.length >= limit) break;
      line(quote(column.name) + " " + column.type_name + (column.primary_key ? " PRIMARY KEY" : "") + (column.nullable ? " NULL" : " NOT NULL"));
    }
    for (const fk of relation.foreign_keys) {
      if (output.length >= limit) break;
      line("FOREIGN KEY (" + fk.columns.map(quote).join(", ") + ") REFERENCES " + quote(fk.ref_schema) + "." + quote(fk.ref_table) + " (" + fk.ref_columns.map(quote).join(", ") + ")");
    }
    line("");
  }
  const last = output.charCodeAt(output.length - 1);
  return last >= 0xd800 && last <= 0xdbff ? output.slice(0, -1) : output;
}

export function useDbCatalog() {
  const api = useApi();
  const cache = useRef(new Map<string, Load<DbCatalog>>());
  const live = useRef(false);
  const [entries, setEntries] = useState<Record<string, Load<DbCatalog>>>({});
  useEffect(() => {
    live.current = true;
    return () => { live.current = false; cache.current.clear(); };
  }, [api]);
  const read = useCallback((connectionId: string, database: string, refresh = false) => {
    const key = JSON.stringify([connectionId, database]);
    if (!refresh && cache.current.has(key)) return;
    const pending: Load<DbCatalog> = { status: "loading" };
    cache.current.set(key, pending);
    setEntries(Object.fromEntries(cache.current));
    // Strict Mode can replace this request before it starts; stale reads can never overwrite a refresh or deletion.
    queueMicrotask(async () => {
      if (!live.current || cache.current.get(key) !== pending) return;
      let result: Load<DbCatalog>;
      try { result = { status: "ready", data: await api.dbCatalog(connectionId, database) }; }
      catch (error) { result = { status: "error", error }; }
      if (!live.current || cache.current.get(key) !== pending) return;
      cache.current.set(key, result);
      setEntries(Object.fromEntries(cache.current));
    });
  }, [api]);
  const discard = useCallback((connectionId: string) => {
    for (const key of cache.current.keys()) if ((JSON.parse(key) as string[])[0] === connectionId) cache.current.delete(key);
    setEntries(Object.fromEntries(cache.current));
  }, []);
  return { entries, read, discard };
}
