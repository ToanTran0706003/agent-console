import type { BackgroundError } from "../bindings/BackgroundError";
import type { BackgroundErrorKind } from "../bindings/BackgroundErrorKind";

const kinds = {
  invalid: true, not_found: true, unsupported: true, corrupt: true,
  too_big: true, too_many_pixels: true, io: true, save: true,
} satisfies Record<BackgroundErrorKind, true>;

// S-BG-3: native command failures are unknown values until their shape is checked.
export function isBackgroundError(error: unknown): error is BackgroundError {
  if (typeof error !== "object" || error === null || Array.isArray(error)) return false;
  const fields = error as Partial<Record<keyof BackgroundError, unknown>>;
  return typeof fields.kind === "string" && Object.hasOwn(kinds, fields.kind)
    && typeof fields.message === "string"
    && [fields.limit, fields.actual, fields.width, fields.height].every(value =>
      value === null || (typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 0xffffffff));
}

export function backgroundErrorTitleKey(kind: string): `settings.bg.error.${BackgroundErrorKind | "unknown"}` {
  return Object.hasOwn(kinds, kind) ? `settings.bg.error.${kind as BackgroundErrorKind}` : "settings.bg.error.unknown";
}
