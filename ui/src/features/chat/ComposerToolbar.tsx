import { useSessions } from "../../state/sessions";
import { ModeChip } from "./ModeChip";
import { ContextRing, ModelChips } from "./AgentControls";
import "./toolbar.css";

/** Attachments and mode lead; model settings and send stay together (S-PM-1). */
export function ComposerToolbar(props: { sessionId: string; attach?: ReactNode; send?: ReactNode }) {
  const session = useSessions(s => s.byId[props.sessionId]);
  if (!session || session.mode !== "chat" || session.agent === "blank") return null;
  return (
    <div className="ctools">
      <div className="ctools-leading">
        {props.attach}
        <ModeChip key={session.id} session={session} />
      </div>
      <span className="ctools-spacer" />
      <div className="ctools-trailing">
        <ModelChips key={`${session.id}:${session.agent}`} session={session} />
        <ContextRing key={session.id} usage={session.context_usage} />
        {props.send}
      </div>
    </div>
  );
}
import type { ReactNode } from "react";
