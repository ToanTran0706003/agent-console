import { expect, test } from "vitest";
import { askMessage, type AskInput } from "./askMessage";
import type { PlanNode } from "../plan/planModel";

const base: AskInput = { sql: "SELECT id FROM public.orders", schema: "    TABLE public.orders\n    id bigint PRIMARY KEY\n", environment: "prod", readOnly: true, language: "vi" };
const node: PlanNode = { id: 0, type: "Seq Scan", relation: "orders", children: [], loops: 2, planRows: 10, actualRows: 20,
  totalCost: 15, ownCost: 12, totalMs: 8, ownMs: 6, share: 1, conditions: [] };

// S-DB-17
test("explain_message_has_sql_schema_and_environment", () => {
  const text = askMessage("explain", base);
  expect(text).toContain("Giải thích");
  expect(text).toContain(base.sql);
  expect(text).toContain(base.schema.trim());
  expect(text).toContain("prod");
  expect(text).toContain("chỉ đọc");
  expect(text).toContain("```sql");
  const english = askMessage("explain", { ...base, language: "en", environment: "staging", readOnly: false });
  expect(english).toContain("Explain"); expect(english).toContain("staging"); expect(english).toContain("write");
});

// S-DB-17
test("fix_message_has_sqlstate_position_hint_and_plan", () => {
  const text = askMessage("fix", { ...base, error: { sqlstate: "42703", message: "missing_column", position: 12, hint: "Use order_id" }, plan: [node] });
  for (const expected of [base.sql, "42703", "missing_column", "12", "Use order_id", "Seq Scan", "orders", "20"]) expect(text).toContain(expected);
});

// S-DB-17
test("write_message_has_description_and_caps_schema", () => {
  const text = askMessage("write", { ...base, description: "Doanh thu theo tháng", schema: "SCHEMA-BEGIN\n" + "x".repeat(7990) + "SECRET-TAIL" });
  expect(text).toContain("Doanh thu theo tháng");
  expect(text).toContain("SCHEMA-BEGIN"); expect(text).not.toContain("SECRET-TAIL");
  expect(text).toContain("SCHEMA-BEGIN\n" + "x".repeat(7987));
  expect(text).not.toContain("x".repeat(7988));
});

// S-DB-17
test("message_never_contains_row_values", () => {
  const extra = { ...base, rows: [["customer-private-value"]], password: "private-password", uri: "postgres://secret@server",
    error: { message: "missing_column", detail: "private-error-detail" }, plan: [{ ...node, rows: ["private-plan-row"] }] };
  for (const kind of ["explain", "fix", "write"] as const) {
    const text = askMessage(kind, extra);
    expect(text).toContain("public.orders");
    for (const secret of ["customer-private-value", "private-password", "postgres://secret@server", "private-error-detail", "private-plan-row"]) expect(text).not.toContain(secret);
  }
});

// S-DB-17: Markdown delimiters inside SQL cannot end its code block, including a maximum-size editor value.
test("sql_fence_handles_backticks_without_argument_stack_overflow", () => {
  const sql = "SELECT 1; -- " + "` ".repeat(131_000) + "\n````\n";
  expect(() => askMessage("explain", { ...base, sql })).not.toThrow();
  const message = askMessage("explain", { ...base, sql });
  expect(message).toContain("`````sql\n" + sql + "\n`````");
});
