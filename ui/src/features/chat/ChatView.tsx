import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { TerminalView } from "../terminal/TerminalView";
import { ChatHeader } from "./ChatHeader";
import { Composer } from "./Composer";
import { Transcript } from "./Transcript";
import "./chat.css";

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
        {tab === "changes" ? <div className="chat-slot" data-testid="changes-slot" /> : null}
      </div>
    </section>
  );
}
