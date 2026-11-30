import { useEffect, useMemo, useRef, useState, type Ref } from "react";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { Icon, type IconName } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { toolSummary, type ToolsBlock } from "./group";
import { ReadPicture } from "./images/ChatPictures";
import { StateGlyph } from "../../ui/StateGlyph";

/** A string value the core cut on its way here: where it sits in the input, the head that came, its full length. */
type Capped = { path: string[]; head: string; n: number };

type Row =
  | { key: number; kind: "tool"; name: string; line: string; status: "running" | "ok" | "failed"; preview: string; read?: string; capped: Capped[] }
  | { key: number; kind: "file"; path: string; change: string; diff: string | null };

const firstLine = (text: string) => text.split(/\r?\n/, 1)[0] ?? "";

// The core's mark where it cut a text (cap.rs): "… [+N]", N the characters left out.
const CUT_MARK = /… \[\+(\d+)\]$/;

/** N of a trailing "… [+N]", else null. */
export function cappedBy(text: string): number | null {
  const match = CUT_MARK.exec(text);
  return match ? Number(match[1]) : null;
}

/** The whole text's length in characters, as the core counts them: the head's plus the N left out. */
const fullLength = (text: string, left: number) => [...text.replace(CUT_MARK, "")].length + left;

/** Every string value of a tool's input that ends with the cut mark. */
function cappedValues(value: unknown, path: string[] = []): Capped[] {
  if (typeof value === "string") {
    const left = cappedBy(value);
    return left === null ? [] : [{ path, head: value, n: fullLength(value, left) }];
  }
  if (value === null || typeof value !== "object") return [];
  return Object.entries(value).flatMap(([key, inner]) => cappedValues(inner, [...path, key]));
}

const valueAt = (value: unknown, path: string[]) =>
  path.reduce<unknown>((at, key) => (at !== null && typeof at === "object" ? (at as Record<string, unknown>)[key] : undefined), value);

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
      const row: Extract<Row, { kind: "tool" }> = { key: seq, kind: "tool", name: e.name, line: inputLine(e.input), status: "running", preview: "", read: readPath(e.name, e.input), capped: cappedValues(e.input) };
      byId.set(e.id, row);
      rows.push(row);
    } else if (e.type === "tool_finished") {
      let row = byId.get(e.id);
      if (!row) {
        row = { key: seq, kind: "tool", name: e.id, line: "", status: "running", preview: "", capped: [] };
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

/** A unified diff with its added and removed lines coloured. */
export function Diff(props: { text: string; preRef?: Ref<HTMLPreElement> }) {
  const lines = props.text.split("\n");
  let hunk = false;
  return (
    <pre ref={props.preRef} tabIndex={props.preRef ? -1 : undefined} className="tg-diff">
      {lines.map((line, i) => {
        if (line.startsWith("@@ ")) hunk = true;
        else if (line.startsWith("diff ")) hunk = false;
        const look = line.startsWith("@@") ? "hunk" : hunk && line.startsWith("+") ? "add" : hunk && line.startsWith("-") ? "del" : "";
        return <span key={i} className={look}>
          {i < lines.length - 1 ? `${line}\n` : line}
        </span>;
      })}
    </pre>
  );
}

type Stored = { kind: "head" } | { kind: "loading" } | { kind: "full"; text: string } | { kind: "failed"; error: unknown } | { kind: "cut" };

/**
 * S-RS-2: the whole of a text the core cut on its way here, read from the stored row on a click and kept in this
 * component only (the store keeps the head; Thu gọn lets it go). A row the core cut when it stored it comes back cut:
 * there is no more to show, so the head stays and the button goes, the focus moving to the text.
 */
function useStored(sessionId: string, seq: number, pick: (event: AgentEvent) => unknown) {
  const api = useApi();
  const [state, setState] = useState<Stored>({ kind: "head" });
  const text = useRef<HTMLPreElement>(null);
  useEffect(() => {
    if (state.kind === "cut") text.current?.focus();
  }, [state.kind]);
  const show = () => {
    if (state.kind === "loading") return;
    setState({ kind: "loading" });
    api.sessionTranscriptItem(sessionId, seq).then(item => {
      const whole = pick(item.event);
      setState(typeof whole !== "string" || cappedBy(whole) !== null ? { kind: "cut" } : { kind: "full", text: whole });
    }, (error: unknown) => setState({ kind: "failed", error }));
  };
  return { state, text, show, hide: () => setState({ kind: "head" }) };
}

/** Hiện đầy đủ / Thu gọn, one button whatever it says, so the focus stays on it; a failed read says so beside it. */
function ShowAll(props: { n: number; stored: ReturnType<typeof useStored> }) {
  const t = useT();
  const { state, show, hide } = props.stored;
  if (state.kind === "cut") return null;
  const busy = state.kind === "loading";
  return (
    <div className="tg-more">
      {state.kind === "failed" ? <span role="alert">{t("rs.tool.loadFailed", { title: errorText(state.error) })}</span> : null}
      <button type="button" className="btn btn-ghost btn-xs" aria-busy={busy || undefined} aria-disabled={busy || undefined}
        onClick={() => (busy ? undefined : state.kind === "full" ? hide() : show())}>
        {state.kind === "full" ? t("rs.tool.showLess") : state.kind === "failed" ? t("error.retry") : t("rs.tool.showAll", { n: props.n })}
      </button>
    </div>
  );
}

/** A value of a tool's input that came cut: nothing until asked, then the whole of it (or the head, if that is all there is). */
function CappedInput(props: { sessionId: string; seq: number; value: Capped }) {
  const { path, head, n } = props.value;
  const stored = useStored(props.sessionId, props.seq, event => (event.type === "tool_started" ? valueAt(event.input, path) : undefined));
  const shown = stored.state.kind === "full" ? stored.state.text : stored.state.kind === "cut" ? head : null;
  return (
    <div className="tg-cut">
      {/* there before the text comes, so a screen reader reads it without the focus moving */}
      <div aria-live="polite">{shown !== null ? <pre ref={stored.text} tabIndex={-1} className="tg-diff">{shown}</pre> : null}</div>
      <ShowAll n={n} stored={stored} />
    </div>
  );
}

/** A diff that came cut: its head, and the whole of it on request. */
function CappedDiff(props: { sessionId: string; seq: number; diff: string; left: number }) {
  const stored = useStored(props.sessionId, props.seq, event => (event.type === "file_changed" ? event.diff : undefined));
  return (
    <div className="tg-cut">
      <div aria-live="polite"><Diff text={stored.state.kind === "full" ? stored.state.text : props.diff} preRef={stored.text} /></div>
      <ShowAll n={fullLength(props.diff, props.left)} stored={stored} />
    </div>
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
  const sessionId = props.sessionId;
  const commands = rows.filter(row => row.kind === "tool" && (row.name === "Bash" || row.name === "PowerShell"));
  const files = [...new Set(rows.flatMap(row => row.kind === "file" ? [row.path] : row.kind === "tool" && ["Write", "Edit", "MultiEdit", "NotebookEdit"].includes(row.name) && row.line ? [row.line] : []))];
  const command = commands[0];
  const first = command?.kind === "tool" ? `$ ${command.line || command.name}` : files[0];
  const rest = command ? commands.length - 1 : files.length - 1;
  const failure = rows.find(row => row.kind === "tool" && row.status === "failed" && row.preview);
  return (
    <div className={`tr-tools${props.block.failed ? " tg-failed" : ""}`}>
      <button ref={props.expandRef} type="button" className="btn btn-ghost btn-xs tg-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        {props.block.failed ? <StateGlyph visual="fail" /> : null}
        {first ? <span className="tg-command" title={first}>{first}</span> : null}{" "}
        {rest > 0 ? <span className="tg-rest">+{t(command ? "look07.commands" : "look07.files", { n: rest })}</span> : null}{" "}
        <span className="tg-counts">{toolSummary(props.block, t)}</span>
        <Icon name="chevr" size={12} />
      </button>
      {!open && failure?.kind === "tool" ? <div className="tg-collapsed-error">{failure.preview}</div> : null}
      {pictures.length > 0 && props.sessionId ? (
        <div className="tr-atts tg-pics">
          {[...new Set(pictures)].map(path => <ReadPicture key={path} sessionId={props.sessionId!} path={path} />)}
        </div>
      ) : null}
      {open ? (
        <ul className="tg-rows">
          {rows.map(row => {
            if (row.kind === "file") {
              const left = row.diff === null ? null : cappedBy(row.diff);
              return (
                <li key={row.key} className="tg-row">
                  <Icon name="diff" size={14} />
                  <b className="tg-name">{row.change}</b>
                  <Tooltip content={row.path}><span className="tg-in">
                    {row.path}
                  </span></Tooltip>
                  {row.diff !== null && left !== null && sessionId
                    ? <CappedDiff sessionId={sessionId} seq={row.key} diff={row.diff} left={left} />
                    : row.diff ? <Diff text={row.diff} /> : null}
                </li>
              );
            }
            return (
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
                {sessionId ? row.capped.map(value => <CappedInput key={value.path.join("\u0000")} sessionId={sessionId} seq={row.key} value={value} />) : null}
              </li>
            );
          })}
        </ul>
      ) : null}
    </div>
  );
}
