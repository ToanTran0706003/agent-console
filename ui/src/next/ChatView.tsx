import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useDeliveries } from "./Delivery";
import { ErrorBoundary } from "../app/ErrorBoundary";
import type { PermissionDecision } from "../bindings/PermissionDecision";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
import { useUi } from "../state/ui";
import { useUnsent } from "../state/unsent";
import { DiffPage } from "./DiffPage";
import { FilePage } from "../features/files/FilePage";
import { useHotkey } from "../ui/hotkeys";
import { TerminalSlot } from "../features/terminal/TerminalStack";
import useChatAppearance from "./settings/panes/chat/effects";
import { Composer } from "./Composer";
import { pendingRequestId } from "../features/chat/group";
import { StallNotice } from "../features/chat/StallNotice";
import { ChatEmptyState, Transcript } from "./Transcript";
import "../features/chat/chat.css";
import { ImageViewerDialog } from "../features/chat/images/ImageViewerDialog";

/** After the card takes the cursor, how long an A or D is still taken for a letter of the message the user was about to type (ms). */
const GRACE_MS = 600;
const IDLE_MS = 1_500;

/**
 * One session's view: what the session was created as, a chat session its conversation with the message box under it, a
 * terminal session its terminal. It has no header (M22-T01n): the tab and the composer name the session and its agent, the
 * title bar's commands menu holds its actions. There are no tabs (user decision 17/11/2026). A viewer, one file's diff
 * or one file of the folder opened from the Details pane, takes the body over until its "← Back" is pressed. The split view (M7) passes `sessionId`;
 * otherwise it shows the open session. With none (or one that is gone) it shows the empty message. `composerLabel` names the
 * message box instead of the agent (the meeting view's worker: "Nhắn riêng cho Worker 2…"). `dock` floats at the end of the
 * transcript, above the message box (the team's worker pill); a terminal session has it under its terminal.
 */
export function ChatView(props: { active?: boolean; sessionId?: string; composerLabel?: string; dock?: ReactNode }) {
  const open = useUi(s => s.currentSessionId);
  const viewer = useUi(s => s.viewer);
  const id = props.sessionId ?? open;
  const session = useSessions(s => (id ? s.byId[id] : undefined));
  const root = useRef<HTMLElement>(null);
  const [sendCount, setSendCount] = useState(0);
  useChatAppearance(root, session?.id);
  const items = useTranscript(s => (id ? s.bySession[id] : undefined));
  const pending = pendingRequestId(items);
  // A/D stay permission-only; focus also follows unanswered question cards.
  const focusPending = useMemo(() => {
    const answeredQuestions = new Set<string>();
    for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
      const event = items![i]!.event;
      if (event.type === "question_resolved") answeredQuestions.add(event.request_id);
      else if ((event.type === "permission_requested" && event.request_id === pending)
        || (event.type === "question_asked" && !answeredQuestions.has(event.request_id))) return event;
    }
    return undefined;
  }, [items, pending]);
  const focusId = focusPending?.request_id;
  const focusType = focusPending?.type;
  const armedAt = useRef(0); // the keys answer only from this moment on
  const cameFrom = useRef<HTMLElement | null>(null); // the message box the card took the cursor from
  const lastBoxKey = useRef<{ box: EventTarget | null; at: number }>({ box: null, at: 0 });
  const composingBox = useRef<EventTarget | null>(null);

  // S-CH-7: A and D work while no input has the cursor, and after Enter the message box keeps it. So a request that arrives
  // while the cursor sits in this chat's idle, empty box takes it, and gives it back once the request is answered,
  // unless the user has put it somewhere else. Recent typing and an open IME composition keep the box's cursor.
  useEffect(() => {
    if (focusId === undefined) {
      const box = cameFrom.current;
      cameFrom.current = null;
      if (box?.isConnected && document.activeElement === document.body) box.focus();
      return;
    }
    const box = document.activeElement;
    const unsent = id ? useUnsent.getState().bySession[id] : undefined;
    const empty = (unsent?.text.trim() ?? "") === "" && (unsent?.attachments.length ?? 0) === 0;
    if (!(box instanceof HTMLTextAreaElement) || !root.current?.contains(box) || box.closest(".composer") === null || !empty) return;
    if (composingBox.current === box || (lastBoxKey.current.box === box && performance.now() - lastBoxKey.current.at < IDLE_MS)) return;
    const selector = focusType === "question_asked" ? ".askcard[data-request-id]" : ".permcard:not(.askcard)[data-request-id]";
    const card = [...root.current.querySelectorAll<HTMLElement>(selector)].find(e => e.dataset.requestId === focusId);
    if (!card) return;
    cameFrom.current = box;
    armedAt.current = Date.now() + GRACE_MS;
    card.focus();
  }, [id, focusId, focusType]);

  // A allows and D denies the newest request nobody has answered. The keys are idle while typing (a reason, a message), with a
  // dialog open, and while the chat is not on screen (a terminal session's keys are the shell's; a diff has hidden the card).
  const shownViewer = props.active === undefined && viewer !== null && viewer.sessionId === id ? viewer : null;
  const deliveries = useDeliveries(session?.mode === "chat" && !shownViewer ? session.id : undefined);
  const answer = (decision: PermissionDecision) => {
    if (!id || !pending || Date.now() < armedAt.current) return;
    // Keys and clicks use the same card handler and its request-local confirmation state.
    const card = [...(root.current?.querySelectorAll<HTMLElement>(".permcard:not(.askcard)[data-request-id]") ?? [])].find(e => e.dataset.requestId === pending);
    card?.querySelector<HTMLButtonElement>(`[data-permission-action="${decision.type}"]`)?.click();
  };
  const keys = { enabled: props.active !== false && pending !== undefined && focusType === "permission_requested" && pending === focusId && session?.mode === "chat" && shownViewer === null };
  useHotkey("a", e => { if (!e.repeat) answer({ type: "allow" }); }, keys);
  useHotkey("d", e => { if (!e.repeat) answer({ type: "deny", reason: null }); }, keys);

  if (!session) return <div className="main-empty"><ChatEmptyState /></div>;

  return (
    <section ref={root} className={`chat${session.mode === "chat" && shownViewer === null ? " chat-column" : ""}`} aria-label={session.title}
      onKeyDownCapture={event => {
        if (event.target instanceof HTMLTextAreaElement && event.target.closest(".composer")) {
          lastBoxKey.current.box = event.target;
          lastBoxKey.current.at = performance.now();
        }
      }}
      onCompositionStartCapture={event => { composingBox.current = event.target; }}
      onCompositionEndCapture={event => { if (composingBox.current === event.target) composingBox.current = null; }}>
      <div className="chat-panel">
        {/* M27-T02: a terminal tab of the workspace shows its own shell, over a chat or a terminal session alike */}
        {props.active === undefined && <TerminalSlot id={shownViewer?.kind === "terminal" ? `tab:${shownViewer.tabId}` : session.mode === "terminal" && !shownViewer ? `session:${session.id}` : undefined} />}
        {shownViewer?.kind === "diff" ? (
          <DiffPage key={`diff-${session.id}`} session={session} viewer={shownViewer} />
        ) : shownViewer?.kind === "file" ? (
          <FilePage key={`file-${session.id}`} session={session} viewer={shownViewer} />
        ) : session.mode === "chat" && !shownViewer ? (
          <div className="chat-body" data-testid="chat-body">
            <Transcript key={`transcript-${session.id}`} sessionId={session.id} sendCount={sendCount} deliveryRows={deliveries.rows} />
            {props.dock}
            <StallNotice session={session} />
            {/* a blank session has no agent: there is nobody to message */}
            {session.agent !== "blank" ? <ErrorBoundary key={`composer-${session.id}`} fallback="inline"><Composer active={props.active} sessionId={session.id} label={props.composerLabel} deliveries={deliveries} onSend={() => setSendCount(n => n + 1)} /></ErrorBoundary> : null}
          </div>
        ) : null}
        {session.mode !== "chat" && !shownViewer ? props.dock : null}
      </div>
      <ImageViewerDialog sessionId={session.id} />
    </section>
  );
}
