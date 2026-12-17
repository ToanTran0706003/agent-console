import type { Session } from "../bindings/Session";
import { ErrorBoundary } from "../app/ErrorBoundary";
import { ChatView } from "./ChatView";
import "./Chat.css";

export function Chat({ session, active, finding, closeFind }: {
  session: Session; active: boolean; finding: boolean; closeFind: () => void;
}) {
  return <ErrorBoundary fallback="inline">
    <ChatView sessionId={session.id} active={active} closeFind={active && finding ? closeFind : undefined} />
  </ErrorBoundary>;
}
