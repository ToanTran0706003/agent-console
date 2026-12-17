import { Fragment, memo, useCallback, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import { ErrorBoundary } from "../app/ErrorBoundary";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { DeliveryRow } from "../bindings/DeliveryRow";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { useT, type Key } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useTranscript } from "../state/transcript";
import { useUi } from "../state/ui";
import { useSettings } from "../state/settings";
import { useUnsent } from "../state/unsent";
import { SETTINGS_BLOCK_DEFAULTS } from "../ipc/seed";
import { Icon } from "../ui/Icon";
import { ErrorState } from "../ui/ErrorState";
import { composing } from "../ui/hotkeys";
import { Tooltip } from "../ui/Tooltip";
import { agentError, foldSubagentRuns, foldTurns, groupIncremental, noticeText, type Block, type GroupCache, type TaskBlock } from "../features/chat/group";
import { DeliveryLabel } from "./Delivery";
import { MessageRail, type RailMessage } from "./MessageRail";
import { MessageBubble } from "../features/chat/MessageBubble";
import { PendingSend } from "./PendingSend";
import { PermissionCard } from "../features/chat/PermissionCard";
import { QuestionCard } from "../features/chat/QuestionCard";
import { TaskCard } from "../features/chat/TaskCard";
import { TaskGroup } from "../features/chat/TaskGroup";
import { Diff } from "../features/chat/ToolRunGroup";
import { TranscriptTools } from "./TranscriptTools";
import { TurnFold, TurnReceipt } from "../features/chat/TurnReceipt";
import { UnknownRow } from "../features/chat/UnknownRow";
import { TeamEventRow } from "../features/team/TeamEventRow";
import { resetOf } from "../features/statusbar/chips";
import "../features/chat/chat.css";

const NONE: TranscriptItem[] = [];
const NO_DELIVERIES: DeliveryRow[] = [];
const NO_TURNS: ReadonlySet<number> = new Set();
const FOLLOW_SLOP = 4;
const JUMP_DISTANCE = 48;
const findPattern = (query: string) => new RegExp(query.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "giu");
/** How many blocks a transcript renders at first, and how many more each "Show earlier" adds (5k blocks took 0.85 s to open). */
const PAGE = 200;

/** "Thought": a button that opens the agent's summary of its reasoning; with no summary (usually) there is nothing to show. */
function Thinking(props: { summary: string | null }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  if (!props.summary) return null;
  return (
    <div className="tr-think">
      <button type="button" className="btn btn-ghost btn-xs think-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="chevr" size={12} />
        {t("thinking.label")}
      </button>
      {open ? <p>{props.summary}</p> : null}
    </div>
  );
}

/** One system line: a notice, an exit, or (`bad`) an error. */
function Line(props: { text: string; bad?: boolean; detail?: string | null }) {
  return (
    <div className={`tr-sys${props.bad ? " err" : ""}`}>
      <span>{props.text}</span>
      {props.detail ? <div className="raw-detail" translate="no">{props.detail}</div> : null}
    </div>
  );
}

/**
 * S-SW-11: "5-hour usage limit reached · back at 14:30". The model when the CLI names one, else the window, and the
 * reset as of when the row is drawn (ponytail: not redrawn as the clock passes it; a timer if that matters).
 */
function limitText(e: Extract<AgentEvent, { type: "limit_reached" }>, t: ReturnType<typeof useT>): string {
  const key = `status.window.${e.window}` as Key;
  const window = e.window === null ? null : t(key) === key ? e.window : t(key);
  const title = e.model !== null ? t("m31t02b.limitModel", { model: e.model })
    : window !== null ? t("m31t02b.limitWindow", { window }) : t("m31t02b.limit");
  const reset = resetOf(e.resets_at, new Date());
  return `${title} · ${reset === null ? t("m31t02b.resetUnknown") : reset.past ? t("m31t02b.backNow") : t("m31t02b.backAt", { time: reset.time })}`;
}

// memo: a streamed token re-renders the transcript; an unchanged block must not parse its markdown again
const BlockView = memo(function BlockView(props: { sessionId: string; block: Block; first: boolean; last: boolean; listRef: RefObject<HTMLDivElement | null>; onToggleTurn: (seq: number) => void }) {
  const t = useT();
  const { sessionId, block, first, last, listRef } = props;
  const hadToolFocus = useRef(false);
  // Record focus before React removes the expand button. A background task takes the same block key.
  const trackToolButton = useCallback((button: HTMLButtonElement | null) => {
    if (!button) return;
    return () => { hadToolFocus.current ||= button.ownerDocument.activeElement === button; };
  }, []);
  useLayoutEffect(() => {
    if (block.kind === "task" && hadToolFocus.current) {
      hadToolFocus.current = false;
      listRef.current?.focus({ preventScroll: true });
    }
  }, [block.kind, listRef]);
  switch (block.kind) {
    case "user":
      return block.item.event.type === "user_message" ? (
        <MessageBubble side="mine" text={block.item.event.text} attachments={block.item.event.attachments} first={first} last={last} sessionId={sessionId} />
      ) : null;
    case "assistant":
      return block.item.event.type === "assistant_text" ? <MessageBubble side="other" text={block.item.event.text} first={first} last={last} sessionId={sessionId} /> : null;
    case "thinking":
      return block.item.event.type === "thinking" ? <Thinking summary={block.item.event.summary} /> : null;
    case "notice": {
      const e = block.item.event;
      if (e.type === "agent_switched") return <Line text={t("next.chat.switched", { from: t("agent." + e.from), to: t("agent." + e.to) })} />;
      if (e.type === "notice") return <Line text={noticeText(e.text, t)} />;
      if (e.type !== "exited") return null;
      // S-CH-8: a failed exit with the agent's last stderr lines reads as an error, its words under it
      const tail = e.code !== 0 ? e.stderr_tail : undefined;
      return <Line text={e.code === null ? t("terminal.exited") : t("terminal.exitedCode", { code: String(e.code) })} bad={!!tail} detail={tail} />;
    }
    case "error": {
      if (block.item.event.type !== "error") return null;
      const { title, detail } = agentError(block.item.event.message, t);
      return <Line text={title} bad detail={detail} />;
    }
    case "limit":
      return block.item.event.type === "limit_reached" ? <Line text={limitText(block.item.event, t)} bad detail={block.item.event.message} /> : null;
    case "unknown":
      return block.item.event.type === "unknown" ? <UnknownRow raw={block.item.event.raw} /> : null;
    case "tools":
      return <TranscriptTools block={block} expandRef={trackToolButton} sessionId={sessionId} />;
    case "task":
      return <TaskCard block={block} />;
    case "task-group":
      return <TaskGroup block={block} />;
    case "team":
      return <TeamEventRow sessionId={sessionId} block={block} />;
    case "receipt":
      return <TurnReceipt block={block} />;
    case "fold":
      return <TurnFold block={block} onToggle={props.onToggleTurn} />;
    case "turn-diff":
      return <section className="card-group turn-diff" aria-label={t("chat.turnChanges")}>
        <h3><Icon name="diff" size={14} />{t("chat.turnChanges")}</h3>
        <ul>{block.files.map(file => <li key={file.path}>
          <span className="turn-diff-kind" aria-hidden="true">{file.change === "add" || file.change === "create" ? "A" : file.change === "delete" ? "D" : "M"}</span>
          <Tooltip content={file.path}><span className="turn-diff-path" aria-label={file.path}>{file.path}</span></Tooltip>
          {file.added !== null && file.removed !== null && <Tooltip content={t("chat.lineCounts", { added: file.added, removed: file.removed })}>
            <span className="turn-diff-counts" aria-label={t("chat.lineCounts", { added: file.added, removed: file.removed })}><span>+{file.added}</span> <span>−{file.removed}</span></span>
          </Tooltip>}
          {file.diff ? <Diff text={file.diff} /> : null}
        </li>)}</ul>
      </section>;
    case "permission":
      return <PermissionCard sessionId={sessionId} request={block.request} resolved={block.resolved} inHistory />;
    case "question":
      return <QuestionCard sessionId={sessionId} request={block.request} resolved={block.resolved} inHistory />;
  }
});

const keyOf = (b: Block): number => (b.kind === "task-group" ? keyOf(b.tasks[0]!) : b.kind === "tools" ? (b.items[0]?.seq ?? 0) : b.kind === "permission" || b.kind === "question" ? b.request.seq : b.kind === "fold" ? b.receipt.item.seq : b.item.seq);
const tasksOf = (block: Block): TaskBlock[] => block.kind === "task-group" ? block.tasks : block.kind === "task" ? [block] : [];

function scrollAnchor(list: HTMLElement) {
  const { top, bottom } = list.getBoundingClientRect();
  for (const child of list.querySelectorAll<HTMLElement>("[data-transcript-row]")) {
    const rect = child.getBoundingClientRect();
    if (rect.height > 0 && rect.bottom > top && rect.top < bottom) {
      return { id: child.dataset.transcriptRow, offset: rect.top - top };
    }
  }
  return null;
}

type EarlierError = { sessionId: string; before: number; error: unknown };

/** Shared empty-state content for the chat and the shell's no-session slot (P3 owns the slot). */
export function ChatEmptyState({ transcript = false }: { transcript?: boolean }) {
  const t = useT();
  const openCreate = useUi(s => s.openCreate);
  const setPaletteOpen = useUi(s => s.setPaletteOpen);
  return <div className="chat-empty">
    <Icon name="chat" size={32} strokeWidth={1.5} />
    <h2>{t(transcript ? "chat.empty" : "p4.empty.title")}</h2>
    <p>{t(transcript ? "p4.empty.description" : "main.empty")}</p>
    <div className="chat-empty-actions">
      <button type="button" className="btn btn-default btn-sm" onClick={event => {
        const textarea = event.currentTarget.closest(".chat-body")?.querySelector<HTMLTextAreaElement>(".compose textarea");
        if (transcript && textarea) textarea.focus();
        else openCreate();
      }}>{t(transcript ? "p4.empty.write" : "p4.empty.create")}</button>
      <button type="button" className="btn btn-ghost btn-sm" onClick={() => transcript ? openCreate() : setPaletteOpen(true)}>{t(transcript ? "p4.empty.create" : "p4.empty.commands")}</button>
    </div>
    <kbd className="kbd">{t("p4.empty.shortcut")}</kbd>
  </div>;
}

/**
 * The conversation of one session: the persisted items grouped into bubbles, tool runs, thinking lines, notices and cards
 * then the agent's draft while it is still writing. It follows the end of the conversation while the
 * reader is at the bottom; a reader who scrolled up is left alone and gets a "Jump to latest" pill instead.
 */
export function Transcript(props: { sessionId: string; sendCount?: number; deliveryRows?: DeliveryRow[]; dockedRequestSeq?: number; closeFind?: () => void }) {
  const t = useT();
  const api = useApi();
  const deliveryRows = props.deliveryRows ?? NO_DELIVERIES;
  const items = useTranscript(s => s.bySession[props.sessionId]) ?? NONE;
  const lineage = useTranscript(s => s.lineage[props.sessionId]);
  const status = useTranscript(s => s.status[props.sessionId]);
  const hasMore = useTranscript(s => s.hasMore[props.sessionId] === true);
  const draft = useTranscript(s => s.drafts[props.sessionId]);
  const sending = useUnsent(s => s.sendingBySession[props.sessionId]?.expect === "transcript");
  const chat = useSettings(s => s.settings?.chat) ?? SETTINGS_BLOCK_DEFAULTS.chat;
  const lastSeen = useTranscript(s => s.lastSeenOnOpen[props.sessionId]) ?? null;
  const boundary = chat.mark_new ? lastSeen : null;
  useLayoutEffect(() => useTranscript.getState().retain(props.sessionId), [props.sessionId]);
  const cache = useRef<GroupCache | null>(null);
  const group = useMemo(() => groupIncremental(cache.current, items, chat.turn_diffs, boundary, lineage), [items, chat.turn_diffs, boundary, lineage]);
  useLayoutEffect(() => { cache.current = group; }, [group]);
  const [query, setQuery] = useState("");
  const [selectedMatch, setSelectedMatch] = useState<string>();
  const findOpen = props.closeFind !== undefined;
  const matches = useMemo(() => {
    if (!findOpen || query.trim() === "") return [];
    const pattern = findPattern(query);
    return items.flatMap(({ seq, event }) => event.type === "user_message" || event.type === "assistant_text"
      ? Array.from(event.text.matchAll(pattern), (_, occurrence) => ({ seq, occurrence, key: `${seq}:${occurrence}` })) : []);
  }, [findOpen, items, query]);
  const matchIndex = Math.max(0, matches.findIndex(match => match.key === selectedMatch));
  const match = matches[matchIndex];
  // the finished turns the reader opened, by their receipt's seq; not kept across sessions or restarts
  const [opened, setOpened] = useState<{ sessionId: string; seqs: ReadonlySet<number> }>({ sessionId: props.sessionId, seqs: NO_TURNS });
  const openTurns = opened.sessionId === props.sessionId ? opened.seqs : NO_TURNS;
  const groupedBlocks = useMemo(() => foldSubagentRuns(group.blocks), [group.blocks]);
  const blocks = useMemo(() => {
    const folded = foldTurns(groupedBlocks, openTurns);
    if (!match || folded.some(block => keyOf(block) === match.seq)) return folded;
    const index = groupedBlocks.findIndex(block => keyOf(block) === match.seq);
    if (index < 0) return folded;
    const end = groupedBlocks.slice(index + 1).find(block => block.kind === "receipt" || block.kind === "user");
    return end?.kind === "receipt" ? foldTurns(groupedBlocks, new Set([...openTurns, end.item.seq])) : folded;
  }, [groupedBlocks, openTurns, match?.seq]);
  const railMessages = useMemo(() => {
    const messages: RailMessage[] = [];
    let current: RailMessage | undefined;
    for (const { seq, event } of items) {
      if (event.type === "user_message") {
        const prompt = event.text.trim() || (event.attachments.length ? t("next.queue.attachments") : "");
        current = prompt ? { id: String(seq), prompt, reply: "" } : undefined;
        if (current) messages.push(current);
      } else if (event.type === "assistant_text" && current && !current.reply) {
        current.reply = event.text.trim();
      }
    }
    return messages;
  }, [items, t]);
  const firstUnseen = useMemo(() => boundary !== null
    ? blocks.findIndex(block => (block.kind === "task-group" ? Math.max(...block.tasks.map(task => task.latestSeq)) : block.kind === "task" ? block.latestSeq : keyOf(block)) > boundary) : -1, [blocks, boundary]);
  const firstPending = useMemo(() => blocks.findIndex(block =>
    (block.kind === "permission" || block.kind === "question") && !block.resolved), [blocks]);
  const listRef = useRef<HTMLDivElement>(null);
  const lastScroll = useRef({ top: 0, max: 0 });
  const followTop = useRef(0);
  const [showJump, setShowJump] = useState(false);
  function moveScroll(list: HTMLDivElement, top: number) {
    const max = Math.max(0, list.scrollHeight - list.clientHeight);
    list.scrollTop = Math.max(0, top);
    lastScroll.current = { top: list.scrollTop, max };
    followTop.current = list.scrollTop;
  }
  const openRetryButton = useRef<HTMLButtonElement>(null);
  const openFailed = status?.kind === "error" && !items.length;
  useLayoutEffect(() => {
    if (!openFailed) return;
    const button = openRetryButton.current, list = listRef.current;
    if (!button || !list) return;
    const active = list.ownerDocument.activeElement;
    // On initial pane load leave focus alone. Keyboard users can still tab to Retry.
    if (active === list.ownerDocument.body && list.closest(".pane-body")) return;
    if (active === list.ownerDocument.body || (active && list.contains(active))) button.focus({ preventScroll: true });
  }, [openFailed, props.sessionId]);
  const following = useRef(true);
  const findField = useRef<HTMLInputElement>(null);
  const findOrigin = useRef<{ top: number; row: ReturnType<typeof scrollAnchor>; following: boolean; focus: HTMLElement | null }>(null);
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    if (findOpen) {
      const focus = list.ownerDocument.activeElement;
      findOrigin.current = { top: list.scrollTop, row: scrollAnchor(list), following: following.current,
        focus: focus instanceof HTMLElement && list.closest(".chat")?.contains(focus) ? focus : null };
      findField.current?.focus({ preventScroll: true });
    } else if (findOrigin.current) {
      const origin = findOrigin.current;
      observer.current?.disconnect();
      anchor.current = null;
      const row = origin.row && list.querySelector<HTMLElement>(`[data-transcript-row="${origin.row.id}"]`);
      moveScroll(list, row && origin.row ? list.scrollTop + row.getBoundingClientRect().top
        - list.getBoundingClientRect().top - origin.row.offset : origin.top);
      following.current = origin.following;
      setShowJump(!origin.following && list.scrollHeight - list.clientHeight - list.scrollTop > JUMP_DISTANCE);
      findOrigin.current = null;
      setQuery("");
      setSelectedMatch(undefined);
    }
  }, [findOpen]);
  const toggleTurn = useCallback((seq: number) => setOpened(previous => {
    const seqs = new Set(previous.sessionId === props.sessionId ? previous.seqs : NO_TURNS);
    // opening a turn leaves the end, so the work it shows does not push the line out of view
    if (seqs.delete(seq) === false) {
      seqs.add(seq);
      following.current = false;
    }
    return { sessionId: props.sessionId, seqs };
  }), [props.sessionId]);
  const askedEarlier = useRef(false);
  useLayoutEffect(() => { askedEarlier.current = false; }, [props.sessionId]);
  const [behind, setBehind] = useState<number | null>(null);
  const previousItems = useRef(items);
  const sent = useRef(props.sendCount);
  // ponytail: the newest blocks only; a "Mới" line older than them shows once the reader asks for earlier blocks
  const [limit, setLimit] = useState(PAGE);
  const [railJump, setRailJump] = useState<string | null>(null);
  const [loadingEarlier, setLoadingEarlier] = useState(false);
  const [earlierError, setEarlierError] = useState<EarlierError>();
  const earlierButton = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const retryFocus = useRef(false);
  const previousRows = useRef<{ sessionId: string; blocks: Block[]; taskKeys: Map<number, number> }>(null);
  const anchor = useRef<{
    top: number; height: number; start: number; first: number | undefined;
    button: HTMLButtonElement | null; row: ReturnType<typeof scrollAnchor>;
    applied: boolean; lastScroll?: number;
  } | null>(null);
  const observer = useRef<ResizeObserver | null>(null);
  const first = items[0]?.seq;
  const prepended = anchor.current !== null && !anchor.current.applied && first !== undefined && first < (anchor.current.first ?? first);
  const oldRows = previousRows.current?.sessionId === props.sessionId ? previousRows.current : null;
  const taskKeys = useMemo(() => {
    const keys = oldRows?.taskKeys ?? new Map<number, number>();
    if (!prepended || !oldRows) return keys;
    const tasks = new Map<string, TaskBlock[]>();
    const currentKeys = new Set(blocks.map(keyOf));
    const firstBeforePrepend = anchor.current?.first ?? 0;
    for (const block of oldRows.blocks.flatMap(tasksOf)) {
      if (currentKeys.has(block.item.seq)) continue;
      const matches = tasks.get(block.id) ?? [];
      matches.push(block);
      tasks.set(block.id, matches);
    }
    const mapped = new Map(keys);
    for (const block of blocks.flatMap(tasksOf)) {
      if (block.item.seq >= firstBeforePrepend) continue;
      // Retain the key of the card whose opener was absorbed, even if a run reused the task ID.
      const old = tasks.get(block.id)?.find(task => task.latestSeq <= block.latestSeq);
      if (old) mapped.set(block.item.seq, keys.get(old.item.seq) ?? old.item.seq);
    }
    return mapped;
  }, [oldRows, blocks, prepended]);
  const rowKey = (block: Block) => taskKeys.get(keyOf(block)) ?? keyOf(block);
  const anchorKey = (block: Block) => block.kind === "receipt" || block.kind === "fold" ? `${rowKey(block)}:${block.kind}` : String(rowKey(block));
  useLayoutEffect(() => { previousRows.current = { sessionId: props.sessionId, blocks, taskKeys }; }, [props.sessionId, blocks, taskKeys]);
  const anchorId = anchor.current?.applied ? anchor.current.row?.id : undefined;
  const anchorIndex = anchorId === undefined ? -1 : blocks.findIndex(block => anchorKey(block) === anchorId);
  const start = prepended ? 0 : Math.min(firstPending < 0 ? blocks.length : firstPending,
    anchorIndex < 0 ? blocks.length : anchorIndex, Math.max(0, blocks.length - limit));
  const before = start === 0 && hasMore ? first : undefined;
  const currentError = earlierError?.sessionId === props.sessionId && earlierError.before === first ? earlierError : undefined;
  useLayoutEffect(() => {
    if (loadingEarlier || !retryFocus.current) return;
    const button = retryButton.current;
    const document = button?.ownerDocument;
    if (document && document.activeElement === document.body) button.focus({ preventScroll: true });
    retryFocus.current = false;
  }, [loadingEarlier, currentError]);
  // When a request brings older blocks into view, keep those blocks visible after the user answers it.
  useLayoutEffect(() => {
    if (firstPending >= 0 && blocks.length - firstPending > limit) setLimit(blocks.length - firstPending);
  }, [blocks.length, firstPending, limit]);

  const releaseAnchor = () => {
    observer.current?.disconnect();
    anchor.current = null;
  };
  const keepAnchor = () => {
    const saved = anchor.current;
    const list = listRef.current;
    if (!saved?.applied || !list) return;
    const row = saved.row && list.querySelector<HTMLElement>(`[data-transcript-row="${saved.row.id}"]`);
    if (row && saved.row) {
      const offset = row.getBoundingClientRect().top - list.getBoundingClientRect().top;
      moveScroll(list, list.scrollTop + offset - saved.row.offset);
    }
    saved.lastScroll = list.scrollTop;
    return row;
  };
  useLayoutEffect(() => releaseAnchor, []);

  // Anything new (an item, a longer draft): stay at the bottom, or tell the reader there is more.
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const previous = previousItems.current;
    previousItems.current = items;
    const sending = sent.current !== props.sendCount;
    sent.current = props.sendCount;
    if (sending && chat.scroll_on_send) {
      releaseAnchor();
      following.current = true;
    }
    if (following.current && !findOrigin.current && !askedEarlier.current && useTranscript.getState().trim(props.sessionId)) return;
    const saved = anchor.current;
    if (saved && !saved.applied && (prepended || start < saved.start)) {
      if (prepended && blocks.length > limit) setLimit(blocks.length);
      if (prepended && oldRows) {
        const shown = new Set(oldRows.blocks.map(block => oldRows.taskKeys.get(keyOf(block)) ?? keyOf(block)));
        const last = previous.at(-1)?.seq ?? Infinity;
        const added = blocks.filter(block => keyOf(block) > last && !shown.has(rowKey(block))).length;
        if (added) setBehind(n => (n ?? 0) + added);
      }
      saved.applied = true;
      following.current = false;
      const row = keepAnchor();
      if (row && typeof ResizeObserver !== "undefined") {
        observer.current ??= new ResizeObserver(keepAnchor);
        for (const child of list.children) {
          observer.current.observe(child);
          if (child === row) break;
        }
      } else if (!row) {
        moveScroll(list, saved.top + list.scrollHeight - saved.height);
        saved.lastScroll = list.scrollTop;
      }
      const { button } = saved;
      const active = list.ownerDocument.activeElement;
      if (button && (active === button || (!button.isConnected && active === list.ownerDocument.body))) {
        const viewport = list.getBoundingClientRect();
        const rect = button.getBoundingClientRect();
        if (!button.isConnected || (rect.height > 0 && (rect.bottom <= viewport.top || rect.top >= viewport.bottom))) {
          (row ?? list).focus({ preventScroll: true });
        }
      }
      return;
    }
    if (saved?.applied) keepAnchor();
    if (following.current && !findOrigin.current) {
      moveScroll(list, list.scrollHeight - list.clientHeight);
      if (showJump) setShowJump(false);
      if (behind !== null) setBehind(null);
    } else {
      setShowJump(list.scrollHeight - list.clientHeight - list.scrollTop > JUMP_DISTANCE);
      let added = 0;
      // A block's key is the item that opened it. Later events can update that block in place.
      // compare by seq, not identity: a re-fetch of the same session brings the same items as new objects
      if (items.length > previous.length && items[previous.length - 1]?.seq === previous.at(-1)?.seq) {
        const appended = new Set(items.slice(previous.length).map(item => item.seq));
        for (let i = blocks.length - 1; i >= 0 && appended.has(keyOf(blocks[i]!)); i--) added++;
      }
      if (added || behind === null) setBehind(n => (n ?? 0) + added);
    }
  }, [items, blocks, draft?.text, props.sessionId, props.sendCount, chat.scroll_on_send, start, prepended, limit, taskKeys]);

  const onScroll = () => {
    const list = listRef.current;
    if (!list) return;
    const top = list.scrollTop;
    const max = Math.max(0, list.scrollHeight - list.clientHeight);
    const prior = lastScroll.current;
    if (Math.abs(top - prior.top) < 1 && max === prior.max) return;
    lastScroll.current = { top, max };
    if (anchor.current?.applied) {
      if (Math.abs(list.scrollTop - (anchor.current.lastScroll ?? list.scrollTop)) < 1) return;
      releaseAnchor();
    } else if (anchor.current) {
      anchor.current.top = list.scrollTop;
      anchor.current.height = list.scrollHeight;
      anchor.current.row = scrollAnchor(list);
    }
    if (following.current) {
      followTop.current = Math.max(followTop.current, top);
      if (followTop.current - top > FOLLOW_SLOP || (prior.max === 0 && max - top > FOLLOW_SLOP)) {
        following.current = false;
      }
    } else if (top > prior.top && max - top <= FOLLOW_SLOP) {
      following.current = true;
      followTop.current = top;
    }
    setShowJump(!following.current && max - top > JUMP_DISTANCE);
    if (following.current) setBehind(null);
  };
  const jump = () => {
    const list = listRef.current;
    if (!list) return;
    releaseAnchor();
    moveScroll(list, list.scrollHeight - list.clientHeight);
    following.current = true;
    setShowJump(false);
    setBehind(null);
    list.focus({ preventScroll: true }); // the pill goes away with the focus on it: the transcript takes it, not the page
  };
  const jumpToMessage = (id: string) => {
    const index = blocks.findIndex(block => block.kind === "user" && anchorKey(block) === id);
    if (index < 0) return;
    releaseAnchor();
    following.current = false;
    if (index < start) setLimit(blocks.length - index + PAGE);
    setRailJump(id);
  };
  useLayoutEffect(() => {
    if (railJump === null) return;
    const list = listRef.current;
    const row = list?.querySelector<HTMLElement>(`[data-transcript-row="${railJump}"]`);
    if (list && row) {
      moveScroll(list, list.scrollTop + row.getBoundingClientRect().top - list.getBoundingClientRect().top);
      setShowJump(list.scrollHeight - list.clientHeight - list.scrollTop > JUMP_DISTANCE);
      setBehind(behind => behind ?? 0);
    }
    setRailJump(null);
  }, [railJump, start]);
  const earlier = (source: HTMLButtonElement | null, fromFind = false) => {
    const list = listRef.current;
    const loadPage = fromFind || start === 0;
    if (!list || loadingEarlier || (loadPage && (!hasMore || first === undefined))) return;
    askedEarlier.current = true;
    releaseAnchor();
    const saved = { top: list.scrollTop, height: list.scrollHeight, start, first,
      button: source === list.ownerDocument.activeElement ? source : null, row: scrollAnchor(list), applied: false };
    anchor.current = saved;
    if (!loadPage) {
      setLimit(blocks.length - start + PAGE);
    } else {
      setLoadingEarlier(true);
      void useTranscript.getState().fetchEarlier(api, props.sessionId).then(applied => {
        if (!applied && anchor.current === saved) releaseAnchor();
      }, error => {
        if (anchor.current !== saved) return;
        const active = list.ownerDocument.activeElement;
        retryFocus.current = !!saved.button && (active === saved.button || active === list.ownerDocument.body);
        releaseAnchor();
        setEarlierError({ sessionId: props.sessionId, before: first!, error });
      }).finally(() => setLoadingEarlier(false));
    }
  };
  const findRow = match ? String(match.seq) : undefined;
  const matchOccurrence = match?.occurrence;
  useLayoutEffect(() => {
    if (findRow === undefined) return;
    const index = blocks.findIndex(block => anchorKey(block) === findRow);
    if (index >= 0 && index < start) {
      setLimit(blocks.length - index + PAGE);
      return;
    }
    const list = listRef.current;
    const row = list?.querySelector<HTMLElement>(`[data-transcript-row="${findRow}"]`);
    if (!row || !list) return;
    releaseAnchor();
    const rect = row.getBoundingClientRect(), viewport = list.getBoundingClientRect();
    if (rect.top < viewport.top || rect.bottom > viewport.bottom) {
      moveScroll(list, list.scrollTop + rect.top - viewport.top);
    }
    if (typeof Highlight === "undefined" || !CSS.highlights) return;
    const body = row.querySelector(".bub") ?? row;
    const pattern = findPattern(query);
    const walker = document.createTreeWalker(body, NodeFilter.SHOW_TEXT);
    let seen = 0;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      for (const hit of (node.textContent ?? "").matchAll(pattern)) {
        if (seen++ !== matchOccurrence) continue;
        const range = document.createRange();
        range.setStart(node, hit.index);
        range.setEnd(node, hit.index + hit[0].length);
        CSS.highlights.set("chat-result", new Highlight(range));
        return () => { CSS.highlights.delete("chat-result"); };
      }
    }
  }, [findRow, matchOccurrence, query, start]);
  function closeFind() {
    const list = listRef.current;
    const original = findOrigin.current?.focus;
    const fallback = list?.closest(".chat")?.querySelector<HTMLElement>(".compose:not([hidden]) textarea") ?? list;
    (original?.isConnected && !original.closest("[hidden], [inert]") ? original : fallback)?.focus({ preventScroll: true });
    props.closeFind?.();
  }
  function stepMatch(direction: 1 | -1) {
    const next = matches[(matchIndex + direction + matches.length) % matches.length];
    if (next) setSelectedMatch(next.key);
  }

  // A bubble belongs to a run when its neighbour is a bubble from the same side; the draft is the agent's next bubble.
  const kindAt = (i: number) => (i < blocks.length ? blocks[i]?.kind : draft ? "assistant" : undefined);
  return (
    <div className="tr" data-testid="transcript">
      {findOpen && <div className="chat-find" data-local-escape onKeyDown={e => {
        if (composing(e)) return;
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          closeFind();
        } else if (e.key === "Enter" && e.target === findField.current) {
          e.preventDefault();
          stepMatch(e.shiftKey ? -1 : 1);
        }
      }}>
        <div className="chat-find-controls">
          <input ref={findField} className="input input-compact" type="search" value={query}
            aria-label={t("next.chat.find")} placeholder={t("next.chat.find")}
            onChange={e => { setQuery(e.target.value); setSelectedMatch(undefined); }} />
          <small role="status">{query.trim() && (match ? t("terminal.findCount", { i: matchIndex + 1, n: matches.length }) : t("terminal.findNone"))}</small>
          <Tooltip content={t("terminal.findPrevious")}><button type="button" className="btn btn-ghost btn-icon-xs"
            aria-label={t("terminal.findPrevious")} disabled={!match} onClick={() => stepMatch(-1)}><Icon name="chevron-up" size={14} /></button></Tooltip>
          <Tooltip content={t("terminal.findNext")}><button type="button" className="btn btn-ghost btn-icon-xs"
            aria-label={t("terminal.findNext")} disabled={!match} onClick={() => stepMatch(1)}><Icon name="chevd" size={14} /></button></Tooltip>
          <Tooltip content={t("terminal.findClose")}><button type="button" className="btn btn-ghost btn-icon-xs"
            aria-label={t("terminal.findClose")} onClick={closeFind}><Icon name="x" size={14} /></button></Tooltip>
        </div>
        <div className="chat-find-scope">
          <small>{t("m39b.transcript.loadedOnly")}</small>
          {hasMore && !currentError && <button type="button" className="btn btn-ghost btn-xs" aria-busy={loadingEarlier} disabled={loadingEarlier}
            onClick={e => { findField.current?.focus({ preventScroll: true }); earlier(e.currentTarget, true); }}>
            {t(loadingEarlier ? "transcript.earlierLoading" : "m39b.transcript.loadEarlier")}
          </button>}
        </div>
        {currentError && !loadingEarlier && <ErrorState error={describeError(currentError.error)} title={t("transcript.earlierFailed")}
          onRetry={() => { findField.current?.focus({ preventScroll: true }); earlier(null, true); }} />}
      </div>}
      <div className="tr-list" ref={listRef} onScroll={onScroll} role="log" aria-label={t("chat.transcript")} tabIndex={-1} data-testid="transcript-list">
        {status?.kind === "error" && !items.length ? <ErrorState error={describeError(status.error)} retryRef={openRetryButton}
          onRetry={() => { void useTranscript.getState().fetch(api, props.sessionId).catch(() => {}); }} /> : null}
        {blocks.length === 0 && !draft && !sending && !hasMore && status?.kind === "loaded" ? <ChatEmptyState transcript /> : null}
        {status?.kind !== "loaded" && status?.kind !== "error" && !items.length
          ? <p className="tr-earlier" role="status">{t("transcript.loading")}</p> : null}
        {start > 0 || before !== undefined ? (
          !loadingEarlier && currentError && !findOpen
            ? <ErrorState error={describeError(currentError.error)} title={t("transcript.earlierFailed")} retryRef={retryButton} onRetry={() => earlier(retryButton.current, true)} />
            : <button ref={earlierButton} type="button" className="btn btn-outline btn-sm tr-earlier"
                aria-disabled={loadingEarlier} aria-busy={loadingEarlier}
                onClick={e => earlier(e.currentTarget)}>
                {loadingEarlier ? t("transcript.earlierLoading") : start > 0
                  ? t("transcript.earlier", { n: Math.min(PAGE, start) }) : t("transcript.earlierUnknown")}
              </button>
        ) : null}
        {blocks.slice(start).map((block, index) => {
          const i = start + index;
          return (
            <Fragment key={anchorKey(block)}>
              {i === firstUnseen ? <div className="tr-new" role="separator" aria-label={t("chat.new")}><span>{t("chat.new")}</span></div> : null}
              <div className="tr-anchor" data-transcript-row={anchorKey(block)} data-find-active={anchorKey(block) === findRow || undefined} tabIndex={-1}>
                <ErrorBoundary fallback="row">
                  {(block.kind === "permission" || block.kind === "question") && block.request.seq === props.dockedRequestSeq && !block.resolved
                    ? null : <BlockView sessionId={props.sessionId} block={block} listRef={listRef} onToggleTurn={toggleTurn} first={i === firstUnseen || kindAt(i - 1) !== block.kind} last={i + 1 === firstUnseen || kindAt(i + 1) !== block.kind} />}
                  {deliveryRows.filter(row => row.seq === keyOf(block)).map(row => (
                    <DeliveryLabel key={row.item.id} failed={row.item.state === "failed"} />
                  ))}
                </ErrorBoundary>
              </div>
            </Fragment>
          );
        })}
        <ErrorBoundary fallback="inline"><PendingSend sessionId={props.sessionId} placement="transcript" /></ErrorBoundary>
        {draft ? <ErrorBoundary fallback="inline" resetKey={draft.id}><MessageBubble side="other" text={draft.text} first={kindAt(blocks.length - 1) !== "assistant"} last busy /></ErrorBoundary> : null}
      </div>
      <MessageRail messages={railMessages} onJump={jumpToMessage} />
      <div className="sr-only" role="status">{draft ? <span key={draft.id}>{t("transcript.writing")}</span> : null}</div>
      {showJump && !findOpen ? (
        <button type="button" className="btn btn-default btn-sm tr-jump" onClick={jump}>
          <Icon name="chevd" size={12} />
          <span>{!behind ? t("transcript.jump") : t("transcript.jumpCount", { n: behind > 99 ? "99+" : behind })}</span>
        </button>
      ) : null}
    </div>
  );
}
