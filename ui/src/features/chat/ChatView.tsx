import { useEffect, useRef, useState } from "react";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import { useSessions } from "../../state/sessions";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { useUnsent } from "../../state/unsent";
import { DiffPage } from "../changes/DiffPage";
import { FilePage } from "../files/FilePage";
import { useHotkey } from "../../ui/hotkeys";
import { TerminalSlot } from "../terminal/TerminalStack";
import useChatAppearance from "../settings/panes/chat/effects";
import { ChatHeader } from "./ChatHeader";
import { Composer } from "./Composer";
import { pendingRequestId } from "./group";
import { ChatEmptyState, Transcript } from "./Transcript";
import "./chat.css";
import { ImageViewerDialog } from "./images/ImageViewerDialog";

/** After the card takes the cursor, how long an A or D is still taken for a letter of the message the user was about to type (ms). */
const GRACE_MS = 600;

/**
 * One session's view: the header, then what the session was created as: a chat session its conversation with the message
 * box under it, a terminal session its terminal. There are no tabs (user decision 17/11/2026). A viewer, one file's diff
 * or one file of the folder opened from the Details pane, takes the body over until its "← Back" is pressed. The split view (M7) passes `sessionId`;
 * otherwise it shows the open session. With none (or one that is gone) it shows the empty message. `composerLabel` names the
 * message box instead of the agent (the meeting view's worker: "Nhắn riêng cho Worker 2…").
 */
export function ChatView(props: { sessionId?: string; composerLabel?: string }) {
  const open = useUi(s => s.currentSessionId);
  const viewer = useUi(s => s.viewer);
  const id = props.sessionId ?? open;
  const session = useSessions(s => (id ? s.byId[id] : undefined));
  const root = useRef<HTMLElement>(null);
  const [sendCount, setSendCount] = useState(0);
  useChatAppearance(root, session?.id);
  const pending = pendingRequestId(useTranscript(s => (id ? s.bySession[id] : undefined)));
  const armedAt = useRef(0); // the keys answer only from this moment on
  const cameFrom = useRef<HTMLElement | null>(null); // the message box the card took the cursor from

  // S-CH-7: A and D work while no input has the cursor, and after Enter the message box keeps it. So a request that arrives
  // while the cursor sits in the empty box takes it (never from a box with something typed in it, nor from any other
  // place), and gives it back to the box once the request is answered, unless the user has put it somewhere else.
  useEffect(() => {
    if (pending === undefined) {
      const box = cameFrom.current;
      cameFrom.current = null;
      if (box?.isConnected && document.activeElement === document.body) box.focus();
      return;
    }
    const box = document.activeElement;
    const unsent = id ? useUnsent.getState().bySession[id] : undefined;
    const empty = (unsent?.text.trim() ?? "") === "" && (unsent?.attachments.length ?? 0) === 0;
    if (!(box instanceof HTMLTextAreaElement) || box.closest(".composer") === null || !empty) return;
    const card = [...document.querySelectorAll<HTMLElement>("[data-request-id]")].find(e => e.dataset.requestId === pending);
    if (!card) return;
    cameFrom.current = box;
    armedAt.current = Date.now() + GRACE_MS;
    card.focus();
  }, [id, pending]);

  // A allows and D denies the newest request nobody has answered. The keys are idle while typing (a reason, a message), with a
  // dialog open, and while the chat is not on screen (a terminal session's keys are the shell's; a diff has hidden the card).
  const shownViewer = viewer !== null && viewer.sessionId === id ? viewer : null;
  const answer = (decision: PermissionDecision) => {
    if (!id || !pending || Date.now() < armedAt.current) return;
    // Keys and clicks use the same card handler and its request-local confirmation state.
    const card = [...(root.current?.querySelectorAll<HTMLElement>("[data-request-id]") ?? [])].find(e => e.dataset.requestId === pending);
    card?.querySelector<HTMLButtonElement>(`[data-permission-action="${decision.type}"]`)?.click();
  };
  const keys = { enabled: pending !== undefined && session?.mode === "chat" && shownViewer === null };
  useHotkey("a", e => { if (!e.repeat) answer({ type: "allow" }); }, keys);
  useHotkey("d", e => { if (!e.repeat) answer({ type: "deny", reason: null }); }, keys);

  if (!session) return <div className="main-empty"><ChatEmptyState /></div>;

  return (
    <section ref={root} className={`chat${session.mode === "chat" && shownViewer === null ? " chat-column" : ""}`} aria-label={session.title}>
      <ChatHeader session={session} />
      <div className="chat-panel">
        <TerminalSlot sessionId={session.mode === "terminal" && !shownViewer ? session.id : undefined} />
        {shownViewer?.kind === "diff" ? (
          <DiffPage key={`diff-${session.id}`} session={session} viewer={shownViewer} />
        ) : shownViewer?.kind === "file" ? (
          <FilePage key={`file-${session.id}`} session={session} viewer={shownViewer} />
        ) : session.mode === "chat" ? (
          <div className="chat-body" data-testid="chat-body">
            <Transcript key={`transcript-${session.id}`} sessionId={session.id} sendCount={sendCount} />
            {/* a blank session has no agent: there is nobody to message */}
            {session.agent !== "blank" ? <Composer key={`composer-${session.id}`} sessionId={session.id} label={props.composerLabel} onSend={() => setSendCount(n => n + 1)} /> : null}
          </div>
        ) : null}
      </div>
      <ImageViewerDialog sessionId={session.id} />
    </section>
  );
}
