import { useSessions } from "../../state/sessions";
import { ModeChip } from "./ModeChip";
import { ModelChips } from "./AgentControls";
import "./toolbar.css";

/** The composer's single toolbar: attachments, fixed-width settings, context and send (S-PM-1). */
export function ComposerToolbar(props: { sessionId: string; attach?: ReactNode; send?: ReactNode }) {
  const session = useSessions(s => s.byId[props.sessionId]);
  if (!session || session.mode !== "chat" || session.agent === "blank") return null;
  return (
    <div className="ctools">
      <div className="ccontrols">
      <ModeChip session={session} />
      <ModelChips key={session.id} session={session} />
      </div>
      {props.attach}
      <span className="ctools-spacer" />
      {props.send}
    </div>
  );
}
import type { ReactNode } from "react";
