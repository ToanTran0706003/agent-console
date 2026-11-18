import type { DbError } from "../bindings/DbError";
import type { DbErrorKind } from "../bindings/DbErrorKind";
import type { DbRejectReason } from "../bindings/DbRejectReason";

const kinds = {
  invalid: true, not_found: true, connect: true, timeout: true, tls: true, auth: true,
  database: true, server: true, closed: true, secret: true, internal: true,
  rejected: true, cancelled: true, expired: true,
} satisfies Record<DbErrorKind, true>;

const reasons = {
  transaction_control: true, must_run_alone: true, copy: true, call: true, do_block: true,
  session_change: true, agent_forbidden: true, unsupported: true, outside_transaction: true, read_only: true,
} satisfies Record<DbRejectReason | "read_only", true>;

type RecognizedDbError = Omit<DbError, "kind" | "rejection"> & {
  kind: string;
  rejection: object | null;
};

export function isDbError(e: unknown): e is RecognizedDbError {
  if (typeof e !== "object" || e === null) return false;
  const { kind, message, sqlstate, detail, hint, position, rejection } = e as Partial<Record<keyof DbError, unknown>>;
  return typeof kind === "string"
    && typeof message === "string"
    && (sqlstate === null || typeof sqlstate === "string")
    && (detail === null || typeof detail === "string")
    && (hint === null || typeof hint === "string")
    && (position === null || typeof position === "number")
    && (rejection === undefined || rejection === null || (typeof rejection === "object" && !Array.isArray(rejection))); // undefined: a DB-R1 core
}

export function dbErrorTitleKey(kind: string): `db.error.${DbErrorKind | "unknown"}` {
  return Object.hasOwn(kinds, kind) ? `db.error.${kind as DbErrorKind}` : "db.error.unknown";
}

export function dbRejectKey(reason: string): `db.reject.${keyof typeof reasons | "unknown"}` {
  return Object.hasOwn(reasons, reason) ? `db.reject.${reason as keyof typeof reasons}` : "db.reject.unknown";
}
