import { useEffect, useRef } from "react";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { useUnsent } from "../../state/unsent";
import { ChangesView } from "../changes/ChangesView";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { TerminalView } from "../terminal/TerminalView";
import { ChatHeader } from "./ChatHeader";
import { Composer } from "./Composer";
import { pendingRequestId } from "./group";
import { Transcript } from "./Transcript";
import "./chat.css";

/** After the card takes the cursor, how long an A or D is still taken for a letter of the message the user was about to type (ms). */
const GRACE_MS = 600;

/**
 * One session's view: the header and the body of the selected tab. Chat, Terminal and Changes each have a slot: the
 * Chat one holds the transcript with the message box under it, the Terminal one the terminal; the Changes one waits for
 * M6. The split view (M7) passes `sessionId`; otherwise it shows the open session. With none (or one that is
 * gone) it shows the empty message.
 */
export function ChatView(props: { sessionId?: string }) {
  const t = useT();
  const open = useUi(s => s.currentSessionId);
  const tab = useUi(s => s.chatTab);
  const id = props.sessionId ?? open;
  const session = useSessions(s => (id ? s.byId[id] : undefined));
  const api = useApi();
  const pending = pendingRequestId(useTranscript(s => (id ? s.bySession[id] : undefined)));
  const answering = useRef(false);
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
  // dialog open, and on the other tabs: the Terminal tab is the shell's.
  const answer = (decision: PermissionDecision) => {
    if (!id || !pending || answering.current || Date.now() < armedAt.current) return;
    answering.current = true;
    api
      .sessionPermission(id, pending, decision)
      .catch(e => flash(errorText(e)))
      .finally(() => {
        answering.current = false;
      });
  };
  const keys = { enabled: pending !== undefined && tab === "chat" };
  useHotkey("a", () => answer({ type: "allow" }), keys);
  useHotkey("d", () => answer({ type: "deny", reason: null }), keys);

  if (!session) return <div className="main-empty">{t("main.empty")}</div>;

  return (
    <section className="chat" aria-label={session.title}>
      <ChatHeader session={session} />
      <div className="chat-panel" role="tabpanel" id={`panel-${session.id}`} aria-labelledby={`tab-${session.id}-${tab}`}>
        {tab === "chat" ? (
          <div className="chat-body" data-testid="chat-body">
            <Transcript key={`transcript-${session.id}`} sessionId={session.id} />
            {/* a terminal session runs the agent in its PTY and a blank one has none: there is nobody to message */}
            {session.mode === "chat" && session.agent !== "blank" ? <Composer key={`composer-${session.id}`} sessionId={session.id} /> : null}
          </div>
        ) : null}
        {tab === "terminal" ? (
          <div className="chat-slot" data-testid="terminal-slot">
            <TerminalView key={session.id} session={session} />
          </div>
        ) : null}
        {tab === "changes" ? (
          <div className="chat-slot" data-testid="changes-slot">
            <ChangesView key={session.id} sessionId={session.id} />
          </div>
        ) : null}
      </div>
    </section>
  );
}
