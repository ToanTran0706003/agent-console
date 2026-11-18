import type { DbError } from "../bindings/DbError";
import type { DbErrorKind } from "../bindings/DbErrorKind";

const kinds = {
  invalid: true, not_found: true, connect: true, timeout: true, tls: true, auth: true,
  database: true, server: true, closed: true, secret: true, internal: true,
} satisfies Record<DbErrorKind, true>;

export function isDbError(e: unknown): e is DbError {
  if (typeof e !== "object" || e === null) return false;
  const { kind, message, sqlstate, detail, hint, position } = e as Partial<Record<keyof DbError, unknown>>;
  return typeof kind === "string" && Object.hasOwn(kinds, kind)
    && typeof message === "string"
    && (sqlstate === null || typeof sqlstate === "string")
    && (detail === null || typeof detail === "string")
    && (hint === null || typeof hint === "string")
    && (position === null || typeof position === "number");
}

export function dbErrorTitleKey(kind: DbErrorKind): `db.error.${DbErrorKind}` {
  return `db.error.${kind}`;
}
