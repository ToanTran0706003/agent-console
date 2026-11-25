import { useMemo, useState, type Ref } from "react";
import { useT } from "../../i18n";
import { Icon, type IconName } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { toolSummary, type ToolsBlock } from "./group";
import { ReadPicture } from "./images/ChatPictures";

type Row =
  | { key: number; kind: "tool"; name: string; line: string; status: "running" | "ok" | "failed"; preview: string; read?: string }
  | { key: number; kind: "file"; path: string; change: string; diff: string | null };

const firstLine = (text: string) => text.split(/\r?\n/, 1)[0] ?? "";

/** What a tool was asked to do, on one line: the command, the file, the pattern…, else the input as JSON. */
function inputLine(input: unknown): string {
  if (typeof input === "string") return firstLine(input);
  if (input === null || typeof input !== "object") return "";
  const fields = input as Record<string, unknown>;
  for (const name of ["command", "file_path", "path", "pattern", "url", "query", "description"]) {
    const value = fields[name];
    if (typeof value === "string" && value !== "") return firstLine(value);
  }
  const json = JSON.stringify(input);
  return json === "{}" ? "" : firstLine(json);
}

/** The file a `Read` tool call opened, when it names one. */
function readPath(name: string, input: unknown): string | undefined {
  const path = name === "Read" && input !== null && typeof input === "object" ? (input as Record<string, unknown>).file_path : undefined;
  return typeof path === "string" && path !== "" ? path : undefined;
}

/** One row per tool (its start and end together) and per file change. */
function toolRows(block: ToolsBlock): Row[] {
  const rows: Row[] = [];
  const byId = new Map<string, Extract<Row, { kind: "tool" }>>();
  for (const { seq, event: e } of block.items) {
    if (e.type === "tool_started") {
      const row: Extract<Row, { kind: "tool" }> = { key: seq, kind: "tool", name: e.name, line: inputLine(e.input), status: "running", preview: "", read: readPath(e.name, e.input) };
      byId.set(e.id, row);
      rows.push(row);
    } else if (e.type === "tool_finished") {
      let row = byId.get(e.id);
      if (!row) {
        row = { key: seq, kind: "tool", name: e.id, line: "", status: "running", preview: "" };
        byId.set(e.id, row);
        rows.push(row);
      }
      row.status = e.ok ? "ok" : "failed";
      row.preview = firstLine(e.output_preview);
    } else if (e.type === "file_changed") {
      rows.push({ key: seq, kind: "file", path: e.path, change: e.kind, diff: e.diff });
    }
  }
  return rows;
}

const diffLook = (line: string) => (line.startsWith("@@") ? "hunk" : line.startsWith("+") && !line.startsWith("+++") ? "add" : line.startsWith("-") && !line.startsWith("---") ? "del" : "");

/** A unified diff with its added and removed lines coloured. */
function Diff(props: { text: string }) {
  const lines = props.text.split("\n");
  return (
    <pre className="tg-diff">
      {lines.map((line, i) => (
        <span key={i} className={diffLook(line)}>
          {i < lines.length - 1 ? `${line}\n` : line}
        </span>
      ))}
    </pre>
  );
}

const TOOL_ICON: Record<string, IconName> = { Bash: "terminal", PowerShell: "terminal", Write: "diff", Edit: "diff", MultiEdit: "diff", NotebookEdit: "diff" };

/**
 * A run of tool calls as one line ("Ran 3 commands, edited 2 files") that opens to what each one did: the tool, what it
 * was asked, whether it worked, and the diff of every file it changed.
 */
export function ToolRunGroup(props: { block: ToolsBlock; expandRef?: Ref<HTMLButtonElement>; sessionId?: string }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const rows = useMemo(() => toolRows(props.block), [props.block]);
  const pictures = props.sessionId ? rows.flatMap(row => row.kind === "tool" && row.status === "ok" && row.read ? [row.read] : []) : [];
  return (
    <div className="tr-tools">
      <button ref={props.expandRef} type="button" className="btn btn-ghost btn-xs tg-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="chevr" size={12} />
        <span>{toolSummary(props.block, t)}</span>
      </button>
      {pictures.length > 0 && props.sessionId ? (
        <div className="tr-atts tg-pics">
          {[...new Set(pictures)].map(path => <ReadPicture key={path} sessionId={props.sessionId!} path={path} />)}
        </div>
      ) : null}
      {open ? (
        <ul className="tg-rows">
          {rows.map(row =>
            row.kind === "file" ? (
              <li key={row.key} className="tg-row">
                <Icon name="diff" size={14} />
                <b className="tg-name">{row.change}</b>
                <Tooltip content={row.path}><span className="tg-in">
                  {row.path}
                </span></Tooltip>
                {row.diff ? <Diff text={row.diff} /> : null}
              </li>
            ) : (
              <li key={row.key} className="tg-row">
                <Icon name={TOOL_ICON[row.name] ?? "zap"} size={14} />
                <b className="tg-name">{row.name}</b>
                <span className="tg-in">{row.line}</span>
                <span className={`tg-st ${row.status}`}>
                  {row.status === "ok" ? <Icon name="check" size={14} title={t("state.done")} /> : row.status === "failed" ? t("tools.failed", { n: 1 }) : t("state.working")}
                </span>
                {row.status === "failed" && row.preview !== "" ? (
                  <Tooltip content={row.preview}><span className="tg-out">
                    {row.preview}
                  </span></Tooltip>
                ) : null}
              </li>
            ),
          )}
        </ul>
      ) : null}
    </div>
  );
}
