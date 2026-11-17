import { useSessions } from "../../state/sessions";
import { ModeChip } from "./ModeChip";
import "./toolbar.css";

/** The chips under the message box of a chat session: what the agent may do without asking (S-PM-1). */
export function ComposerToolbar(props: { sessionId: string }) {
  const session = useSessions(s => s.byId[props.sessionId]);
  if (!session || session.mode !== "chat" || session.agent === "blank") return null;
  return (
    <div className="ctools">
      <ModeChip session={session} />
    </div>
  );
}
