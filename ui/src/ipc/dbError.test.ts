import { expect, it } from "vitest";
import { en } from "../i18n/en";
import { vi } from "../i18n/vi";
import { dbErrorTitleKey, dbRejectKey, isDbError } from "./dbError";

// S-DB-3
it("accepts structured errors from both the current and newer Rust commands", () => {
  const base = { message: "message", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
  for (const kind of ["rejected", "cancelled", "expired", "future_kind"]) {
    expect(isDbError({ ...base, kind })).toBe(true);
  }
  expect(isDbError({ ...base, kind: "rejected", rejection: {
    reason: "read_only", statement: 0, from: 0, to: 6, token: "DELETE",
  } })).toBe(true);
  expect(isDbError({ ...base, kind: "rejected", rejection: "invalid" })).toBe(false);
  expect(dbErrorTitleKey("future_kind")).toBe("db.error.unknown");
  expect(dbErrorTitleKey("toString")).toBe("db.error.unknown");
  expect(dbErrorTitleKey("expired")).toBe("db.error.expired");
  expect(dbRejectKey("future_reason")).toBe("db.reject.unknown");
});

// S-DB-3
it("requires the DB-R2 rejection field even for errors that have no rejection", () => {
  const base = { kind: "invalid", message: "message", sqlstate: null, detail: null, hint: null, position: null };
  expect(isDbError(base)).toBe(false);
  expect(isDbError({ ...base, rejection: undefined })).toBe(false);
  expect(isDbError({ ...base, rejection: [] })).toBe(false);
});

// S-DB-3
it("gives every rejection reason a short translation in both languages", () => {
  const reasons = ["transaction_control", "must_run_alone", "copy", "call", "do_block",
    "session_change", "agent_forbidden", "unsupported", "outside_transaction", "read_only"];
  for (const reason of reasons) {
    const key = dbRejectKey(reason);
    expect(key).toBe(`db.reject.${reason}`);
    expect(en[key]).toBeTruthy();
    expect(vi[key]).toBeTruthy();
  }
});
