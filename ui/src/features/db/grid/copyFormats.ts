import type { DbColumnMeta } from "../../../bindings/DbColumnMeta";
import type { RowStore } from "../resultPaging";
import type { GridSelection } from "./ResultsGrid";
import { csvCell, markdownCell } from "./resultFormats";

export type CopyFormat = "tsv" | "csv" | "json" | "markdown" | "insert";
type Options = { headers: boolean; table?: string };
const quote = (name: string) => `"${name.replaceAll('"', '""')}"`;
const tsvCell = (value: string | null) => value !== null && /[\t\r\n"]/.test(value)
  ? `"${value.replaceAll('"', '""')}"` : value ?? "";
function literal(value: string | null, type: string): string {
  if (value === null) return "NULL";
  if (type === "bool" && /^(t|f|true|false)$/i.test(value)) return /^(t|true)$/i.test(value) ? "TRUE" : "FALSE";
  if (["int2", "int4", "int8", "numeric", "float4", "float8", "oid"].includes(type) && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value)) return value;
  return `'${value.replaceAll("'", "''")}'`;
}

// Yield one row at a time so large clipboard operations can pause between frames.
export function* copySelectionParts(format: CopyFormat, columns: DbColumnMeta[], store: RowStore, sel: GridSelection, opts: Options): Generator<string> {
  const top = Math.max(0, sel ? Math.min(sel.anchor.row, sel.end.row) : 0);
  const bottom = Math.min(store.length - 1, sel ? Math.max(sel.anchor.row, sel.end.row) : store.length - 1);
  const left = Math.max(0, sel && !sel.wholeRow ? Math.min(sel.anchor.col, sel.end.col) : 0);
  const right = Math.min(columns.length - 1, sel && !sel.wholeRow ? Math.max(sel.anchor.col, sel.end.col) : columns.length - 1);
  const meta = columns.slice(left, right + 1);
  if (!meta.length || bottom < top || format === "insert" && !opts.table) return;
  const names = meta.map(col => col.name);
  const duplicate = new Set(names).size !== names.length;
  const markdownLine = (values: string[]) => `| ${values.map(markdownCell).join(" | ")} |`;
  const header = format === "tsv" ? names.map(tsvCell).join("\t") : format === "csv" ? names.map(csvCell).join(",") : "";
  if ((format === "tsv" || format === "csv") && opts.headers) yield header + (format === "csv" ? "\r\n" : "\n");
  if (format === "markdown" && opts.headers) yield markdownLine(names) + "\n" + markdownLine(names.map(() => "---")) + "\n";
  if (format === "insert") yield `INSERT INTO ${opts.table} (${names.map(quote).join(", ")}) VALUES `;
  if (format === "json") yield duplicate ? `{"columns":${JSON.stringify(names)},"rows":[` : "[\n";
  for (let i = top; i <= bottom; i++) {
    const source = store.row(i);
    const values = meta.map((_, col) => source[left + col] ?? null);
    const last = i === bottom;
    if (format === "tsv") yield values.map(tsvCell).join("\t") + (last ? "" : "\n");
    if (format === "csv") {
      const line = values.map(csvCell).join(",");
      yield line + (!last || names.length === 1 && line === "" ? "\r\n" : "");
    }
    if (format === "markdown") yield markdownLine(values.map(value => value ?? "")) + (last ? "" : "\n");
    if (format === "insert") yield `(${values.map((value, col) => literal(value, meta[col]!.type_name)).join(", ")})${last ? ";" : ", "}`;
    if (format === "json") yield duplicate ? JSON.stringify(values) + (last ? "" : ",")
      : JSON.stringify(Object.fromEntries(names.map((name, col) => [name, values[col]])), null, 2).split("\n").map(line => `  ${line}`).join("\n") + (last ? "\n" : ",\n");
  }
  if (format === "json") yield duplicate ? "]}" : "]";
}

export function copySelection(format: CopyFormat, columns: DbColumnMeta[], store: RowStore, sel: GridSelection, opts: Options): string {
  return Array.from(copySelectionParts(format, columns, store, sel, opts)).join("");
}
