import { useEffect, useMemo, useRef } from "react";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useTeam } from "../../state/team";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { ChatView } from "../../next/ChatView";
import { dismissDetailsOnEscape } from "../details/DetailsPane";
import { usePeeks } from "../grid/SplitView";
import { buildMembers } from "./members";
import { WorkerActions } from "./WorkerActions";
import { WorkerDock } from "./WorkerDock";
import "./team.css";

function BackShortcut({ onBack }: { onBack(): void }) {
  useHotkey("escape", e => {
    if (dismissDetailsOnEscape(e)) return;
    if (useUi.getState().selectedSessions.size) return;
    onBack();
  }, { priority: true });
  return null;
}

/**
 * The team board (S-TEAM-3): the lead's chat, or a worker's own chat under "‹ Về phiên chính" (Esc too) and the card of
 * what it needs from you. Both have the worker pill at the end of the transcript, which opens the list of workers.
 */
export function MeetingView({ leadId }: { leadId: string }) {
  const t = useT();
  const api = useApi();
  const sessions = useSessions(s => s.byId);
  const currentId = useUi(s => s.currentSessionId);
  const language = useUi(s => s.language);
  const view = useTeam(s => s.byLead[leadId]) ?? null;
  const lead = sessions[leadId];
  const stage = useRef<HTMLDivElement>(null);
  // The team's numbers are read once when its board opens; `team-changed` keeps them after that (no polling).
  useEffect(() => {
    const before = useTeam.getState().byLead[leadId];
    // an event that came while this read was on its way is newer than it
    void api.teamView(leadId).then(read => { if (useTeam.getState().byLead[leadId] === before) useTeam.getState().set(read); }, e => flash(describeError(e)));
  }, [api, leadId]);
  // `language`: the labels ("Worker 2") are in the current language
  const members = useMemo(() => lead ? buildMembers(lead, Object.values(sessions), view) : [], [lead, sessions, view, language]);
  const peeks = usePeeks(members.flatMap(m => m.sessionId ? [m.sessionId] : []));
  const worker = members.find(m => m.sessionId !== undefined && m.sessionId === currentId);
  const workerId = worker?.sessionId;
  const back = () => useUi.getState().openSession(leadId);
  // The form is the lead's: a terminal lead's board shows each member's terminal (ChatView) and no composer.
  return <section className={`meeting-view${lead?.mode === "terminal" ? " terminal" : ""}`} aria-label={t("team.meeting")}>
    <div ref={stage} className="team-stage">
      {worker ? <div className="team-stage-back"><button type="button" className="btn btn-ghost btn-sm" onClick={back}>
        <Icon name="chevl" size={14} />{t("team.back")}
      </button></div> : null}
      {/* the open worker's failed or resumable state keeps its buttons above its chat */}
      {worker && workerId ? <WorkerActions key={worker.key} stage member={worker} session={sessions[workerId]} peek={peeks[workerId]}
        // the focus goes home: the message box, or in the terminal form (no message box) the terminal's own input
        onDone={() => (stage.current?.querySelector<HTMLTextAreaElement>(".composer textarea")
          ?? stage.current?.querySelector<HTMLTextAreaElement>(".xterm-helper-textarea"))?.focus()} /> : null}
      <ChatView sessionId={workerId ?? leadId}
        composerLabel={worker ? t("team.workerPlaceholder", { n: worker.ordinal ?? 0 }) : undefined}
        dock={<WorkerDock leadId={leadId} members={members} sessions={sessions} peeks={peeks} view={view} currentId={currentId} />} />
      {worker ? <BackShortcut key={worker.key} onBack={back} /> : null}
    </div>
  </section>;
}
