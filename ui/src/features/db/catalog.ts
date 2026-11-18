import type { DbObject } from "../../bindings/DbObject";
import type { DbObjectKind } from "../../bindings/DbObjectKind";
import type { IconName } from "../../ui/Icon";

export type ObjectLocation = { database: string; schema: string; object: DbObject };
export type QueryCatalog = {
  schemas: string[];
  tables: { schema: string; name: string; columns?: string[] }[];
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
