import { useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useDeliveries } from "./Delivery";
import { ErrorBoundary } from "../app/ErrorBoundary";
import type { PermissionDecision } from "../bindings/PermissionDecision";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
import { useUi } from "../state/ui";
import { useUnsent } from "../state/unsent";
import { useT } from "../i18n";
import { DiffPage } from "./DiffPage";
import { FilePage } from "../features/files/FilePage";
import { useHotkey } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { TerminalSlot } from "../features/terminal/TerminalStack";
import useChatAppearance from "./settings/panes/chat/effects";
import { Composer } from "./Composer";
import { pendingRequestId } from "../features/chat/group";
import { PermissionCard } from "../features/chat/PermissionCard";
import { QuestionCard } from "../features/chat/QuestionCard";
import { StallNotice } from "../features/chat/StallNotice";
import { ChatEmptyState, Transcript } from "./Transcript";
import "../features/chat/chat.css";
import "./Chat.css";
import { TranscriptMediaViewer } from "./TranscriptMediaViewer";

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
export function ChatView(props: { active?: boolean; sessionId?: string; composerLabel?: string; dock?: ReactNode; closeFind?: () => void }) {
  const t = useT();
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
  const request = useMemo(() => {
    const answeredQuestions = new Set<string>();
    for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
      const item = items![i]!;
      const { event } = item;
      if (event.type === "question_resolved") answeredQuestions.add(event.request_id);
      else if ((event.type === "permission_requested" && event.request_id === pending)
        || (event.type === "question_asked" && !answeredQuestions.has(event.request_id))) return item;
    }
    return undefined;
  }, [items, pending]);
  const requestEvent = request?.event;
  const requestKey = request ? JSON.stringify([id, request.seq]) : undefined;
  const [presentation, setPresentation] = useState<{ key: string; collapsed: boolean }>();
  const presented = requestKey !== undefined && presentation?.key === requestKey;
  const expanded = presented && !presentation.collapsed;
  const requestBodyId = useId();
  const requestDock = useRef<HTMLDivElement>(null);
  const composerDock = useRef<HTMLDivElement>(null);
  const requestHadFocus = useRef(false);
  const focusNext = useRef<"request" | "composer" | null>(null);
  const armedAt = useRef(0); // the keys answer only from this moment on
  const lastBoxKey = useRef<{ box: EventTarget | null; at: number }>({ box: null, at: 0 });
  const composingBox = useRef<EventTarget | null>(null);

  const shownViewer = props.active === undefined && viewer !== null && viewer.sessionId === id ? viewer : null;
  const chatShown = session?.mode === "chat" && shownViewer === null;
  const active = props.active !== false && chatShown;
  const deliveries = useDeliveries(chatShown ? session.id : undefined);

  // Inspect the current focus before folding the editor. S-CH-7 keeps recent typing and IME input in the box.
  useLayoutEffect(() => {
    if (!chatShown) return;
    if (!requestKey) {
      if (active && requestHadFocus.current && document.activeElement === document.body) focusNext.current = "composer";
      requestHadFocus.current = false;
      setPresentation(undefined);
      return;
    }
    const unsent = id ? useUnsent.getState().bySession[id] : undefined;
    const box = document.activeElement;
    const inBox = box instanceof HTMLTextAreaElement && composerDock.current?.contains(box);
    const typing = Boolean(inBox && (unsent?.text.trim() || unsent?.attachments.length
      || composingBox.current === box || (lastBoxKey.current.box === box && performance.now() - lastBoxKey.current.at < IDLE_MS)));
    if (presented) return;
    if (active && !typing && (inBox || (requestHadFocus.current && (box === document.body || requestDock.current?.contains(box))))) {
      focusNext.current = "request";
    }
    armedAt.current = inBox && !typing ? Date.now() + GRACE_MS : 0;
    setPresentation({ key: requestKey, collapsed: typing });
  }, [chatShown, active, id, requestKey, presented]);

  useLayoutEffect(() => {
    // Queue and delivery recovery share the composer container and stay available above the editor.
    const editor = composerDock.current?.querySelector<HTMLElement>(".compose");
    if (editor) {
      editor.hidden = expanded;
      editor.toggleAttribute("inert", expanded);
    }
    if (!active || (requestKey && !presented)) return;
    const next = focusNext.current;
    focusNext.current = null;
    if (next === "request" && expanded) requestDock.current?.querySelector<HTMLElement>(".permcard")?.focus();
    if (next === "composer" && !expanded) editor?.querySelector("textarea")?.focus();
  }, [active, chatShown, id, requestKey, presented, expanded]);

  // A allows and D denies the newest request nobody has answered. The keys are idle while typing (a reason, a message), with a
  // dialog open, and while the chat is not on screen (a terminal session's keys are the shell's; a diff has hidden the card).
  const answer = (decision: PermissionDecision) => {
    if (!id || !pending || Date.now() < armedAt.current) return;
    // Keys and clicks use the same card handler and its request-local confirmation state.
    const card = requestDock.current?.querySelector<HTMLElement>(".permcard");
    card?.querySelector<HTMLButtonElement>(`[data-permission-action="${decision.type}"]`)?.click();
  };
  const keys = { enabled: active && expanded && requestEvent?.type === "permission_requested" };
  useHotkey("a", e => { if (!e.repeat) answer({ type: "allow" }); }, keys);
  useHotkey("d", e => { if (!e.repeat) answer({ type: "deny", reason: null }); }, keys);

  if (!session) return <div className="main-empty"><ChatEmptyState /></div>;

  const agent = t(`agent.${session.agent}`);
  const requestTitle = requestEvent?.type === "permission_requested"
    ? t("perm.needs", { agent, tool: requestEvent.tool })
    : requestEvent?.type === "question_asked" ? requestEvent.questions[0]?.question || t("ask.needs", { agent }) : "";
  const toggleRequest = () => {
    if (!requestKey) return;
    focusNext.current = expanded ? "composer" : "request";
    setPresentation({ key: requestKey, collapsed: expanded });
  };
  const requestToggle = (
    <button type="button" className="btn btn-ghost btn-icon-sm chat-request-toggle"
      aria-label={t(expanded ? "next.chat.collapseRequest" : "next.chat.expandRequest")}
      aria-expanded={expanded} aria-controls={requestBodyId} onClick={toggleRequest}>
      <Icon name={expanded ? "chevd" : "chevron-up"} size={16} />
    </button>
  );

  return (
    <section ref={root} className={`chat${session.mode === "chat" && shownViewer === null ? " chat-column" : ""}`} aria-label={session.title}
      onKeyDownCapture={event => {
        if (event.target instanceof HTMLTextAreaElement && event.target.closest(".composer")) {
          lastBoxKey.current.box = event.target;
          lastBoxKey.current.at = performance.now();
        }
      }}
      onCompositionStartCapture={event => { composingBox.current = event.target; }}
      onCompositionEndCapture={event => { if (composingBox.current === event.target) composingBox.current = null; }}
      onBlurCapture={event => { if (composingBox.current === event.target) composingBox.current = null; }}>
      <div className="chat-panel">
        {/* M27-T02: a terminal tab of the workspace shows its own shell, over a chat or a terminal session alike */}
        {props.active === undefined && <TerminalSlot id={shownViewer?.kind === "terminal" ? `tab:${shownViewer.tabId}` : session.mode === "terminal" && !shownViewer ? `session:${session.id}` : undefined} />}
        {shownViewer?.kind === "diff" ? (
          <DiffPage key={`diff-${session.id}`} session={session} viewer={shownViewer} />
        ) : shownViewer?.kind === "file" ? (
          <FilePage key={`file-${session.id}`} session={session} viewer={shownViewer} />
        ) : session.mode === "chat" && !shownViewer ? (
          <div className="chat-body" data-testid="chat-body">
            <Transcript key={`transcript-${session.id}`} sessionId={session.id} sendCount={sendCount} deliveryRows={deliveries.rows}
              dockedRequestSeq={request?.seq} closeFind={props.closeFind} />
            {props.dock}
            <StallNotice session={session} />
            {request ? (
              <div ref={requestDock} className="chat-request-dock" data-expanded={expanded}
                onFocus={() => { requestHadFocus.current = true; }}
                onBlur={event => {
                  if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) requestHadFocus.current = false;
                }}>
                <div className="chat-request-card" id={requestBodyId} hidden={!expanded} inert={!expanded}>
                  <ErrorBoundary key={requestKey} fallback="row">
                    {requestEvent?.type === "question_asked"
                      ? <QuestionCard sessionId={session.id} request={request} dockToggle={expanded ? requestToggle : undefined} />
                      : <PermissionCard sessionId={session.id} request={request} dockToggle={expanded ? requestToggle : undefined} />}
                  </ErrorBoundary>
                </div>
                {!expanded && <><span className="chat-request-title" title={requestTitle}>{requestTitle}</span>{requestToggle}</>}
              </div>
            ) : null}
            <div ref={composerDock} className="chat-composer-dock" data-request-expanded={expanded}>
              {/* a blank session has no agent: there is nobody to message */}
              {session.agent !== "blank" ? <ErrorBoundary key={`composer-${session.id}`} fallback="inline"><Composer active={active && !expanded} sessionId={session.id} label={props.composerLabel} deliveries={deliveries} onSend={() => setSendCount(n => n + 1)} /></ErrorBoundary> : null}
            </div>
          </div>
        ) : null}
        {session.mode !== "chat" && !shownViewer ? props.dock : null}
      </div>
      <TranscriptMediaViewer sessionId={session.id} active={active} />
    </section>
  );
}
