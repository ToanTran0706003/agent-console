import type { SessionPeek } from "../../bindings/SessionPeek";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { Icon, type IconName } from "../../ui/Icon";
import type { TaskBlock } from "../chat/group";
import type { Member } from "./members";

const icons: Record<Member["status"], IconName> = { running: "activity", waiting: "clock", needs: "hand", done: "check", failed: "alert", stopped: "stop", queued: "clock" };

export function TeamTile({ member, index, peek, task, updatedAt, onSelect }: {
  member: Member; index: number; peek?: SessionPeek; task?: TaskBlock; updatedAt?: string; onSelect(): void;
}) {
  const t = useT();
  const language = useUi(s => s.language);
  const label = member.kind === "lead" ? t("team.lead") : member.kind === "subagent" && member.label === "team.subagent" ? t("team.subagent") : member.label;
  const status = t(`team.status.${member.status}`);
  const feed = task ? task.steps.slice(-3).map(step => [step.tool, step.text].filter(Boolean).join(" "))
    : (peek?.pending_permission ? `${peek.pending_permission.tool} ${peek.pending_permission.input_summary}` : peek?.last_agent_text ?? "").split(/\r?\n/).slice(-3);
  const time = updatedAt && !Number.isNaN(Date.parse(updatedAt))
    ? new Intl.DateTimeFormat(locales[language], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(new Date(updatedAt)) : null;
  return <button type="button" className={`team-tile${member.needsYou ? " needs-you" : ""}`} data-status={member.status}
    data-member-key={member.key} aria-label={`${label} ${member.title} ${status}`} onClick={onSelect}>
    <span className="team-chip-number" aria-hidden="true">{index + 1}</span>
    <span className="team-tile-head">
      <span className="team-avatar"><Icon name={member.kind === "subagent" ? "bot" : member.kind === "lead" ? "users" : "terminal"} size={20} /></span>
      <span className="team-tile-name"><strong>{label}</strong><span title={member.title}>{member.title}</span></span>
      <span className="badge badge-secondary team-status"><Icon name={member.needsYou ? "hand" : icons[member.status]} size={12} /><span>{status}</span></span>
    </span>
    <span className="team-tile-feed">{feed.map((line, i) => <span key={i} title={line}>{line}</span>)}</span>
    <span className="team-tile-foot">{time ? <time dateTime={updatedAt}>{time}</time> : null}</span>
  </button>;
}
