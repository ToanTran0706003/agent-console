import type { DbColumnMeta } from "../../../bindings/DbColumnMeta";

type Rows = (string | null)[][];
type Format = "csv" | "json" | "markdown";

export function csvCell(value: string | null) {
  if (value === null) return "";
  return value === "" || value.startsWith(" ") || value.endsWith(" ") || /[",\r\n]/.test(value)
    ? `"${value.replaceAll('"', '""')}"` : value;
}
export const markdownCell = (value: string) => value
  .replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")
  .replace(/[\\|`*_~\[\]]/g, "\\$&").replace(/\r\n|[\r\n]/g, "<br>");

export function formatResult(format: Format, columns: DbColumnMeta[], rows: Rows): string {
  const names = columns.map(column => column.name);
  const values = (row: Rows[number]) => names.map((_, index) => row[index] ?? null);
  if (format === "json") {
    // PostgreSQL permits duplicate output names. In that case, keep every value by ordinal.
    return JSON.stringify(new Set(names).size === names.length
      ? rows.map(row => Object.fromEntries(names.map((name, index) => [name, row[index] ?? null])))
      : { columns: names, rows: rows.map(values) }, null, 2);
  }
  if (format === "csv") {
    const lines = [names.map(csvCell).join(","), ...rows.map(row => values(row).map(csvCell).join(","))];
    // Terminate a final one-column NULL record so it survives as a blank line.
    if (names.length === 1 && lines.at(-1) === "") lines.push("");
    return lines.join("\r\n");
  }
  const line = (cells: string[]) => `| ${cells.map(markdownCell).join(" | ")} |`;
  return [line(names), line(names.map(() => "---")), ...rows.map(row => line(values(row).map(value => value ?? "")))].join("\n");
}

export function sqlBlock(sql: string): string {
  let length = 3;
  for (const run of sql.matchAll(/`+/g)) length = Math.max(length, run[0].length + 1);
  const fence = "`".repeat(length);
  return `${fence}sql\n${sql}\n${fence}`;
}

/** Indent valid JSON without reserializing numbers, duplicate keys, or string escapes. */
export function prettyJson(value: string): string {
  try { JSON.parse(value); } catch { return value; }
  const tokens = value.matchAll(/"(?:[^"\\]|\\.)*"|[{}\[\],:]|[^\s{}\[\],:"]+/g);
  const parts: string[] = [];
  let previous = "";
  let depth = 0;
  for (const [token] of tokens) {
    const closes = token === "}" || token === "]";
    const followsOpen = previous === "{" || previous === "[";
    if (closes) depth--;
    if (previous === "," || (followsOpen && !closes) || (closes && !followsOpen)) {
      parts.push("\n", "  ".repeat(depth));
    } else if (previous === ":") {
      parts.push(" ");
    }
    parts.push(token);
    if (token === "{" || token === "[") depth++;
    previous = token;
  }
  return parts.join("");
}
