import { useLayoutEffect, useMemo, useRef, useState } from "react";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { Icon } from "../../ui/Icon";
import { groupTranscript, noticeText, type Block } from "./group";
import { MessageBubble } from "./MessageBubble";
import { PermissionCard } from "./PermissionCard";
import { QuestionCard } from "./QuestionCard";
import { ToolRunGroup } from "./ToolRunGroup";
import "./chat.css";

const NONE: TranscriptItem[] = [];
/** How far from the bottom (px) the reader still counts as following the conversation. */
const NEAR_BOTTOM = 40;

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
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name={open ? "chevd" : "chevr"} size={14} />
        {t("thinking.label")}
      </button>
      {open ? <p>{props.summary}</p> : null}
    </div>
  );
}

/** One system line: a notice, an exit, or (`bad`) an error. */
function Line(props: { text: string; bad?: boolean }) {
  return (
    <div className={`tr-sys${props.bad ? " err" : ""}`}>
      <span>{props.text}</span>
    </div>
  );
}

function BlockView(props: { sessionId: string; block: Block; first: boolean; last: boolean }) {
  const t = useT();
  const { sessionId, block, first, last } = props;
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
      return e.type === "exited" ? <Line text={e.code === null ? t("terminal.exited") : t("terminal.exitedCode", { code: e.code })} /> : null;
    }
    case "error":
      return block.item.event.type === "error" ? <Line text={noticeText(block.item.event.message, t)} bad /> : null;
    case "tools":
      return <ToolRunGroup block={block} />;
    case "permission":
      return <PermissionCard sessionId={sessionId} request={block.request} resolved={block.resolved} />;
    case "question":
      return <QuestionCard sessionId={sessionId} request={block.request} resolved={block.resolved} />;
  }
}

const keyOf = (b: Block) => (b.kind === "tools" ? (b.items[0]?.seq ?? 0) : b.kind === "permission" || b.kind === "question" ? b.request.seq : b.item.seq);

/**
 * The conversation of one session: the persisted items grouped into bubbles, tool runs, thinking lines, notices and cards
 * (`groupTranscript`), then the agent's draft while it is still writing. It follows the end of the conversation while the
 * reader is at the bottom; a reader who scrolled up is left alone and gets a "Jump to latest" pill instead.
 */
export function Transcript(props: { sessionId: string }) {
  const t = useT();
  const items = useTranscript(s => s.bySession[props.sessionId]) ?? NONE;
  const draft = useTranscript(s => s.drafts[props.sessionId]);
  const blocks = useMemo(() => groupTranscript(items), [items]);
  const listRef = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  const [behind, setBehind] = useState(false);

  // Anything new (an item, a longer draft): stay at the bottom, or tell the reader there is more.
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    if (following.current) list.scrollTop = list.scrollHeight - list.clientHeight;
    else setBehind(true);
  }, [blocks, draft?.text]);

  const onScroll = () => {
    const list = listRef.current;
    if (!list) return;
    following.current = list.scrollHeight - list.scrollTop - list.clientHeight <= NEAR_BOTTOM;
    if (following.current) setBehind(false);
  };
  const jump = () => {
    const list = listRef.current;
    if (!list) return;
    list.scrollTop = list.scrollHeight - list.clientHeight;
    following.current = true;
    setBehind(false);
  };

  // A bubble belongs to a run when its neighbour is a bubble from the same side; the draft is the agent's next bubble.
  const kindAt = (i: number) => (i < blocks.length ? blocks[i]?.kind : draft ? "assistant" : undefined);
  return (
    <div className="tr" data-testid="transcript">
      <div className="tr-list" ref={listRef} onScroll={onScroll} role="log" aria-label={t("chat.transcript")} data-testid="transcript-list">
        {blocks.length === 0 && !draft ? <p className="chat-empty">{t("chat.empty")}</p> : null}
        {blocks.map((block, i) => (
          <BlockView key={keyOf(block)} sessionId={props.sessionId} block={block} first={kindAt(i - 1) !== block.kind} last={kindAt(i + 1) !== block.kind} />
        ))}
        {draft ? <MessageBubble side="other" text={draft.text} first={kindAt(blocks.length - 1) !== "assistant"} last busy /> : null}
      </div>
      {behind ? (
        <button type="button" className="tr-jump" onClick={jump}>
          {t("transcript.jump")}
        </button>
      ) : null}
    </div>
  );
}
