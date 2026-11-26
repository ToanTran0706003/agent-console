import type { DbEnvironment } from "../../../bindings/DbEnvironment";
import type { PlanNode } from "../plan/planModel";
import vi from "../../../i18n/settings/db11.vi";
import en from "../../../i18n/settings/db11.en";

export type AskKind = "explain" | "fix" | "write";
export type AskInput = { sql: string; description?: string; error?: { sqlstate?: string; message: string; position?: number; hint?: string };
  plan?: PlanNode[]; schema: string; environment: DbEnvironment; readOnly: boolean; language: "vi" | "en" };
export function askMessage(kind: AskKind, input: AskInput): string {
  const t = (key: keyof typeof vi) => (input.language === "vi" ? vi : en)[key];
  const code = (text: string) => text.replace(/\r\n?/g, "\n").split("\n").map(line => "    " + line).join("\n");
  const parts: string[] = [t(`db.ask.prompt.${kind}`),
    `${t("db.ask.prompt.environment")}: ${input.environment}\n${t("db.ask.prompt.access")}: ${t(input.readOnly ? "db.ask.readOnly" : "db.ask.writable")}`];
  if (kind === "write") parts.push(`## ${t("db.ask.prompt.description")}\n\n${code(input.description ?? "")}`);
  else {
    const fence = "`".repeat((input.sql.match(/`+/g) ?? []).reduce((length, run) => Math.max(length, run.length + 1), 3));
    parts.push(`## ${t("db.ask.prompt.sql")}\n\n${fence}sql\n${input.sql}\n${fence}`);
  }
  if (kind === "fix" && input.error) {
    const error = input.error;
    const fields = [[t("db.ask.prompt.message"), error.message], [t("db.ask.prompt.state"), error.sqlstate],
      [t("db.ask.prompt.position"), error.position], [t("db.ask.prompt.hint"), error.hint]];
    parts.push(`## ${t("db.ask.prompt.error")}\n\n${fields.filter(([, value]) => value !== undefined).map(([label, value]) => code(`${label}: ${value}`)).join("\n")}`);
  }
  if (input.plan?.length) {
    const stack = [...input.plan].reverse(); const lines: string[] = [];
    while (stack.length) {
      const node = stack.pop()!;
      lines.push(`${node.type}${node.relation ? " " + node.relation : ""}: ${t("db.ask.prompt.cost")}=${node.totalCost}, ${t("db.ask.prompt.loops")}=${node.loops}, ${t("db.ask.prompt.rows")}=${node.actualRows ?? node.planRows}${node.totalMs === undefined ? "" : `, ${t("db.ask.prompt.time")}=${node.totalMs} ms`}`);
      for (let index = node.children.length - 1; index >= 0; index--) stack.push(node.children[index]!);
    }
    parts.push(`## ${t("db.ask.prompt.plan")}\n\n${code(lines.join("\n"))}`);
  }
  let schema = input.schema.slice(0, 8000);
  if (/[\ud800-\udbff]$/.test(schema)) schema = schema.slice(0, -1);
  parts.push(`## ${t("db.ask.prompt.schema")}\n\n${schema}`, t("db.ask.prompt.response"));
  return parts.join("\n\n");
}
