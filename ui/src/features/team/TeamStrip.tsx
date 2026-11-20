import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { useT } from "../../i18n";
import type { TaskBlock } from "../chat/group";
import type { Member } from "./members";
import { TeamTile } from "./TeamTile";

export function TeamStrip({ members, chips, sessions, tasks, peeks, taskTimes, onSelect }: {
  members: Member[]; chips: boolean; sessions: Record<string, Session>; tasks: TaskBlock[];
  peeks: Record<string, SessionPeek | undefined>; taskTimes: Record<number, string>; onSelect(member: Member): void;
}) {
  const t = useT();
  return <div className={`team-strip${chips ? " team-strip-chips" : ""}`} role="group" aria-label={t("team.members")}>
    {members.length ? members.map((member, index) => {
      const task = member.taskId ? tasks.find(b => b.id === member.taskId) : undefined;
      return <TeamTile key={member.key} member={member} index={index} task={task}
        session={member.sessionId ? sessions[member.sessionId] : undefined}
        peek={member.sessionId ? peeks[member.sessionId] : undefined}
        updatedAt={task ? taskTimes[task.latestSeq] : member.sessionId ? sessions[member.sessionId]?.updated_at : undefined}
        onSelect={() => onSelect(member)} />;
    }) : <p className="team-strip-empty">{t("team.empty")}</p>}
  </div>;
}
