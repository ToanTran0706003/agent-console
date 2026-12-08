import { useEffect, useMemo, useRef, useState, type Ref } from "react";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { Icon, type IconName } from "../../ui/Icon";
import { COMMAND_TOOLS, EDIT_TOOLS, TEAM_TOOL, type ToolsBlock } from "./group";
import { ReadPicture } from "./images/ChatPictures";
import { StateGlyph } from "../../ui/StateGlyph";
import { teamCallText } from "../team/TeamEventRow";
import { formatDuration } from "./TurnReceipt";

/** A string value the core cut on its way here: where it sits in the input, the head that came, its full length. */
type Capped = { path: string[]; head: string; n: number };

type FileRow = { key: number; kind: "file"; path: string; change: string; diff: string | null };
type ToolRow = {
  key: number; kind: "tool"; name: string; input: unknown; status: "running" | "ok" | "failed"; output: string;
  startedAt: string | null; endedAt: string | null; read?: string; capped: Capped[]; files: FileRow[];
};
type Row = ToolRow | FileRow;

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

/** One row per tool call (its start, end and the files it changed together), and per file change no call reported. */
function toolRows(block: ToolsBlock): Row[] {
  const rows: Row[] = [];
  const byId = new Map<string, ToolRow>();
  for (const { seq, at, event: e } of block.items) {
    if (e.type === "tool_started") {
      const row: ToolRow = { key: seq, kind: "tool", name: e.name, input: e.input, status: "running", output: "", startedAt: at, endedAt: null,
        read: readPath(e.name, e.input), capped: cappedValues(e.input), files: [] };
      byId.set(e.id, row);
      rows.push(row);
    } else if (e.type === "tool_finished") {
      let row = byId.get(e.id);
      if (!row) {
        row = { key: seq, kind: "tool", name: e.id, input: null, status: "running", output: "", startedAt: null, endedAt: null, capped: [], files: [] };
        byId.set(e.id, row);
        rows.push(row);
      }
      row.status = e.ok ? "ok" : "failed";
      row.output = e.output_preview;
      row.endedAt = at;
    } else if (e.type === "file_changed") {
      // adapters name a change after its call: `<tool id>` or `<tool id>:<n>`
      const file: FileRow = { key: seq, kind: "file", path: e.path, change: e.kind, diff: e.diff };
      const owner = byId.get(e.id) ?? byId.get(e.id.replace(/:\d+$/, ""));
      if (owner) owner.files.push(file);
      else rows.push(file);
    }
  }
  return rows;
}

type Label = { icon: IconName; verb: string; target: string; code?: boolean };
const field = (input: unknown, name: string) => {
  const value = input !== null && typeof input === "object" ? (input as Record<string, unknown>)[name] : undefined;
  return typeof value === "string" ? value : "";
};

/**
 * What a tool call reads as, in words (M28-T03): a verb and its target, "Chạy npm test", "Đọc order_total.dart". A team call
 * reads as its team line; another MCP tool as "server / tool"; any other tool by its name with what it was asked.
 */
export function callLabel(name: string, input: unknown, t: ReturnType<typeof useT>): Label {
  if (name.startsWith(TEAM_TOOL)) return { icon: "users", verb: teamCallText(t, name, input), target: "" };
  const target = inputLine(input);
  if (COMMAND_TOOLS.has(name)) return { icon: "terminal", verb: t("tools.verb.run"), target, code: true };
  if (name === "Read") return { icon: "file", verb: t("tools.verb.read"), target };
  if (name === "Write") return { icon: "diff", verb: t("tools.verb.write"), target };
  if (EDIT_TOOLS.has(name)) return { icon: "diff", verb: t("tools.verb.edit"), target: field(input, "notebook_path") || target };
  if (name === "Grep" || name === "Glob" || name === "WebSearch") return { icon: "search", verb: t("tools.verb.search"), target };
  if (name === "WebFetch") return { icon: "link", verb: t("tools.verb.fetch"), target };
  const mcp = /^mcp__(.+?)__(.+)$/.exec(name);
  return { icon: "zap", verb: mcp ? `${mcp[1]} / ${mcp[2]}` : name, target };
}

const changeWord = (change: string) =>
  change === "add" || change === "create" ? "tools.change.add" : change === "delete" || change === "remove" ? "tools.change.delete" : "tools.change.modify";

/** A file's name first, its folder after it in the meta colour. */
function splitPath(path: string): [string, string] {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut < 0 ? [path, ""] : [path.slice(cut + 1), path.slice(0, cut)];
}

const FILE_ICONS = new Set<IconName>(["file", "diff"]);

/** A changed file's diff: its head and the whole of it on request when the core cut it. */
function FileDiff({ file, sessionId }: { file: FileRow; sessionId?: string }) {
  const left = file.diff === null ? null : cappedBy(file.diff);
  return file.diff !== null && left !== null && sessionId
    ? <CappedDiff sessionId={sessionId} seq={file.key} diff={file.diff} left={left} />
    : file.diff ? <Diff text={file.diff} /> : null;
}

/**
 * One call as one plain row (S-CH-2): its icon, verb, target, and how long it took once done. The row is a button that
 * opens what the call did: the whole of a long command, the output the core keeps (its first 400 characters), the diff of each file it
 * changed, and its duration. A failed call starts open on its error.
 */
function ToolLine({ row, sessionId, buttonRef }: { row: Row; sessionId?: string; buttonRef?: Ref<HTMLButtonElement> }) {
  const t = useT();
  const [open, setOpen] = useState<boolean | null>(null);
  const tool = row.kind === "tool" ? row : null;
  const isOpen = open ?? tool?.status === "failed";
  const label: Label = tool ? callLabel(tool.name, tool.input, t) : { icon: "diff", verb: t(changeWord(row.kind === "file" ? row.change : "")), target: row.kind === "file" ? row.path : "" };
  const [name, folder] = FILE_ICONS.has(label.icon) ? splitPath(label.target) : [label.target, ""];
  const took = tool?.startedAt && tool.endedAt ? Date.parse(tool.endedAt) - Date.parse(tool.startedAt) : NaN;
  const time = Number.isFinite(took) && took >= 0 ? took >= 1000 ? formatDuration(took, t) : t("tools.underSecond") : null;
  // ponytail: the row shows a command's first line; the detail repeats it only when there is more to read (heuristic width)
  const full = tool && label.code ? field(tool.input, "command") : "";
  const command = full.includes("\n") || full.length > LONG_COMMAND ? full : "";
  const files = tool ? tool.files : row.kind === "file" ? [row] : [];
  return (
    <li className={`tg-row${tool ? ` ${tool.status}` : ""}`}>
      <button ref={buttonRef} type="button" className="tg-line" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
        <Icon name={label.icon} size={14} />
        <span className="tg-verb">{label.verb}</span>{" "}
        {name ? <span className={`tg-target${label.code ? " tg-code" : ""}`} title={label.target}>{name}</span> : null}{" "}
        {folder ? <span className="tg-dir">{folder}</span> : null}{" "}
        <span className="tg-meta">
          {tool?.status === "running" ? <StateGlyph visual="work" label={t("state.working")} />
            : tool?.status === "failed" ? <StateGlyph visual="fail" label={t("state.error")} /> : null}{" "}
          {time && took >= 1000 ? <span>{time}</span> : null}
          <Icon name="chevr" size={12} />
        </span>
      </button>
      {isOpen ? (
        <div className="tg-detail">
          {command ? <pre className="tg-cmd">{`$ ${command}`}</pre> : null}
          {tool && sessionId ? tool.capped.map(value => <CappedInput key={value.path.join("\u0000")} sessionId={sessionId} seq={tool.key} value={value} />) : null}
          {files.map(file => <div key={file.key} className="tg-file">
            {files.length > 1 ? <span className="tg-note">{t(changeWord(file.change))} {file.path}</span> : null}
            <FileDiff file={file} sessionId={sessionId} />
          </div>)}
          {tool?.output ? <pre className="tg-out">{tool.output}</pre> : null}
          {tool && [...tool.output].length >= OUTPUT_KEPT ? <p className="tg-note">{t("tools.outputCut", { n: OUTPUT_KEPT })}</p> : null}
          {time && tool?.status !== "running" ? <p className="tg-note">{t("tools.took", { time })}</p> : null}
        </div>
      ) : null}
    </li>
  );
}

/** The characters of a call's output the core keeps (agents/mod.rs `preview`). */
const OUTPUT_KEPT = 400;
/** About what one row shows of a command in mono at 1536 px; a longer one is repeated whole in the detail. */
const LONG_COMMAND = 80;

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

/** A run of tool calls: one quiet row per call, and the pictures the agent read under them. */
export function ToolRunGroup(props: { block: ToolsBlock; expandRef?: Ref<HTMLButtonElement>; sessionId?: string }) {
  const rows = useMemo(() => toolRows(props.block), [props.block]);
  const pictures = props.sessionId ? rows.flatMap(row => row.kind === "tool" && row.status === "ok" && row.read ? [row.read] : []) : [];
  return (
    <div className="tr-tools">
      <ul className="tg-rows">
        {rows.map((row, i) => <ToolLine key={row.key} row={row} sessionId={props.sessionId} buttonRef={i === 0 ? props.expandRef : undefined} />)}
      </ul>
      {pictures.length > 0 && props.sessionId ? (
        <div className="tr-atts tg-pics">
          {[...new Set(pictures)].map(path => <ReadPicture key={path} sessionId={props.sessionId!} path={path} />)}
        </div>
      ) : null}
    </div>
  );
}
