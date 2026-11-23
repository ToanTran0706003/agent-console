import { Fragment, memo, useCallback, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { agentError, groupTranscript, noticeText, type Block } from "./group";
import { MessageBubble } from "./MessageBubble";
import { PermissionCard } from "./PermissionCard";
import { QuestionCard } from "./QuestionCard";
import { TaskCard } from "./TaskCard";
import { ToolRunGroup } from "./ToolRunGroup";
import { UnknownRow } from "./UnknownRow";
import "./chat.css";

const NONE: TranscriptItem[] = [];
/** How far from the bottom (px) the reader still counts as following the conversation. */
const NEAR_BOTTOM = 40;
/** How many blocks a transcript renders at first, and how many more each "Show earlier" adds (5k blocks took 0.85 s to open). */
const PAGE = 200;

/** "Thought": a line, or a button that opens the agent's summary of its reasoning when it gave one (usually it does not). */
function Thinking(props: { summary: string | null }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  if (!props.summary) {
    return (
      <div className="tr-think">
        <span>{t("thinking.label")}</span>
      </div>
    );
  }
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

// memo: a streamed token re-renders the transcript; an unchanged block must not parse its markdown again
const BlockView = memo(function BlockView(props: { sessionId: string; block: Block; first: boolean; last: boolean; listRef: RefObject<HTMLDivElement | null> }) {
  const t = useT();
  const { sessionId, block, first, last, listRef } = props;
  const hadToolFocus = useRef(false);
  // Record focus before React removes the expand button. A background task takes the same block key.
  const trackToolButton = useCallback((button: HTMLButtonElement | null) => {
    if (!button) return;
    return () => { hadToolFocus.current = button.ownerDocument.activeElement === button; };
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
        <MessageBubble side="mine" text={block.item.event.text} attachments={block.item.event.attachments} first={first} last={last} />
      ) : null;
    case "assistant":
      return block.item.event.type === "assistant_text" ? <MessageBubble side="other" text={block.item.event.text} first={first} last={last} /> : null;
    case "thinking":
      return block.item.event.type === "thinking" ? <Thinking summary={block.item.event.summary} /> : null;
    case "notice": {
      const e = block.item.event;
      if (e.type === "notice") return <Line text={noticeText(e.text, t)} />;
      return e.type === "exited" ? <Line text={e.code === null ? t("terminal.exited") : t("terminal.exitedCode", { code: String(e.code) })} /> : null;
    }
    case "error": {
      if (block.item.event.type !== "error") return null;
      const { title, detail } = agentError(block.item.event.message, t);
      return <Line text={title} bad detail={detail} />;
    }
    case "unknown":
      return block.item.event.type === "unknown" ? <UnknownRow raw={block.item.event.raw} /> : null;
    case "tools":
      return <ToolRunGroup block={block} expandRef={trackToolButton} />;
    case "task":
      return <TaskCard block={block} />;
    case "turn-diff":
      return <section className="card-group turn-diff" aria-label={t("chat.turnChanges")}>
        <h3><Icon name="diff" size={14} />{t("chat.turnChanges")}</h3>
        <ul>{block.files.map(file => <li key={file.path}>
          <Tooltip content={file.path}><span className="turn-diff-path" aria-label={file.path}>{file.path}</span></Tooltip>
          {file.added !== null && file.removed !== null && <Tooltip content={t("chat.lineCounts", { added: file.added, removed: file.removed })}>
            <span className="turn-diff-counts" aria-label={t("chat.lineCounts", { added: file.added, removed: file.removed })}><span>+{file.added}</span> <span>−{file.removed}</span></span>
          </Tooltip>}
        </li>)}</ul>
      </section>;
    case "permission":
      return <PermissionCard sessionId={sessionId} request={block.request} resolved={block.resolved} />;
    case "question":
      return <QuestionCard sessionId={sessionId} request={block.request} resolved={block.resolved} />;
  }
});

const keyOf = (b: Block) => (b.kind === "tools" ? (b.items[0]?.seq ?? 0) : b.kind === "permission" || b.kind === "question" ? b.request.seq : b.item.seq);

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
 * (`groupTranscript`), then the agent's draft while it is still writing. It follows the end of the conversation while the
 * reader is at the bottom; a reader who scrolled up is left alone and gets a "Jump to latest" pill instead.
 */
export function Transcript(props: { sessionId: string; sendCount?: number }) {
  const t = useT();
  const items = useTranscript(s => s.bySession[props.sessionId]) ?? NONE;
  const draft = useTranscript(s => s.drafts[props.sessionId]);
  const chat = useSettings(s => s.settings?.chat) ?? SETTINGS_BLOCK_DEFAULTS.chat;
  const lastSeen = useTranscript(s => s.lastSeenOnOpen[props.sessionId]) ?? null;
  const boundary = chat.mark_new ? lastSeen : null;
  const blocks = useMemo(() => groupTranscript(items, chat.turn_diffs, boundary), [items, chat.turn_diffs, boundary]);
  const firstUnseen = boundary !== null ? blocks.findIndex(block => (block.kind === "task" ? block.latestSeq : keyOf(block)) > boundary) : -1;
  const listRef = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  const [behind, setBehind] = useState<number | null>(null);
  const previousItems = useRef(items);
  const sent = useRef(props.sendCount);
  // ponytail: the newest blocks only; a "Mới" line older than them shows once the reader asks for earlier blocks
  const [limit, setLimit] = useState(PAGE);
  const start = Math.max(0, blocks.length - limit);

  // Anything new (an item, a longer draft): stay at the bottom, or tell the reader there is more.
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const previous = previousItems.current;
    previousItems.current = items;
    const sending = sent.current !== props.sendCount;
    sent.current = props.sendCount;
    if (sending && chat.scroll_on_send) following.current = true;
    if (following.current) {
      list.scrollTop = list.scrollHeight - list.clientHeight;
      setBehind(null);
    } else {
      let added = 0;
      // A block's key is the item that opened it. Later events can update that block in place.
      // compare by seq, not identity: a re-fetch of the same session brings the same items as new objects
      if (items.length > previous.length && items[previous.length - 1]?.seq === previous.at(-1)?.seq) {
        const appended = new Set(items.slice(previous.length).map(item => item.seq));
        for (let i = blocks.length - 1; i >= 0 && appended.has(keyOf(blocks[i]!)); i--) added++;
      }
      setBehind(n => (n ?? 0) + added);
    }
  }, [items, blocks, draft?.text, props.sendCount, chat.scroll_on_send]);

  const onScroll = () => {
    const list = listRef.current;
    if (!list) return;
    following.current = list.scrollHeight - list.scrollTop - list.clientHeight <= NEAR_BOTTOM;
    if (following.current) setBehind(null);
  };
  const jump = () => {
    const list = listRef.current;
    if (!list) return;
    list.scrollTop = list.scrollHeight - list.clientHeight;
    following.current = true;
    setBehind(null);
    list.focus({ preventScroll: true }); // the pill goes away with the focus on it: the transcript takes it, not the page
  };
  const earlier = () => {
    setLimit(n => n + PAGE);
    if (start <= PAGE) listRef.current?.focus({ preventScroll: true }); // the last page: the button goes, the transcript keeps the focus
  };

  // A bubble belongs to a run when its neighbour is a bubble from the same side; the draft is the agent's next bubble.
  const kindAt = (i: number) => (i < blocks.length ? blocks[i]?.kind : draft ? "assistant" : undefined);
  return (
    <div className="tr" data-testid="transcript">
      <div className="tr-list" ref={listRef} onScroll={onScroll} role="log" aria-label={t("chat.transcript")} tabIndex={-1} data-testid="transcript-list">
        {blocks.length === 0 && !draft ? <ChatEmptyState transcript /> : null}
        {start > 0 ? (
          <button type="button" className="btn btn-outline btn-sm tr-earlier" onClick={earlier}>
            {t("transcript.earlier", { n: Math.min(PAGE, start) })}
          </button>
        ) : null}
        {blocks.map((block, i) => i < start ? null : (
          <Fragment key={keyOf(block)}>
            {i === firstUnseen ? <div className="tr-new" role="separator" aria-label={t("chat.new")}><span>{t("chat.new")}</span></div> : null}
            <BlockView sessionId={props.sessionId} block={block} listRef={listRef} first={i === firstUnseen || kindAt(i - 1) !== block.kind} last={i + 1 === firstUnseen || kindAt(i + 1) !== block.kind} />
          </Fragment>
        ))}
        {draft ? <MessageBubble side="other" text={draft.text} first={kindAt(blocks.length - 1) !== "assistant"} last busy /> : null}
      </div>
      {behind !== null ? (
        <button type="button" className="btn btn-default btn-sm tr-jump" onClick={jump}>
          <Icon name="chevd" size={12} />
          <span>{behind === 0 ? t("transcript.jump") : t("transcript.jumpCount", { n: behind > 99 ? "99+" : behind })}</span>
        </button>
      ) : null}
    </div>
  );
}
