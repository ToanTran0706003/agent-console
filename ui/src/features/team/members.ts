import type { QueuedWorker } from "../../bindings/QueuedWorker";
import type { Session } from "../../bindings/Session";
import type { TeamView } from "../../bindings/TeamView";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { t } from "../../i18n";
import { groupTranscript } from "../chat/group";
import { needsYou } from "../sidebar/status";

export type Member = { key: string; kind: "lead" | "subagent" | "worker" | "queued"; label: string; title: string;
  sessionId?: string; taskId?: string; needsYou: boolean; status: "running" | "waiting" | "needs" | "done" | "failed" | "stopped" | "queued";
  /** The n of "Worker n": a worker's place among its lead's workers by start time (a queued one is numbered after the started ones). */
  ordinal?: number;
  /** A worker that waits for a free slot has no session yet, only its place in the queue. */
  queued?: QueuedWorker };

function sessionMember(session: Session, kind: "lead" | "worker"): Member {
  const status: Member["status"] = session.state === "working" || session.state === "starting" ? "running"
    : session.state === "needs_permission" ? "needs" : session.state === "error" ? "failed"
    : session.state === "waiting_input" ? session.unread ? "needs" : "waiting"
    : session.state === "done" ? "done" : "stopped";
  return { key: session.id, kind, label: kind === "lead" ? "team.lead" : session.title, title: session.title,
    sessionId: session.id, needsYou: needsYou(session), status };
}

/**
 * Lead/sub-agent fallback labels stay translation keys; numbered worker labels use the current locale.
 * The lead needs you while one of its spawn requests waits for an answer (it cannot go on without it); queued workers come
 * last, in the order of the queue.
 */
export function buildMembers(lead: Session, sessions: Session[], leadItems: TranscriptItem[], view: TeamView | null): Member[] {
  const workers = sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === lead.id)
    .sort((a, b) => a.created_at.localeCompare(b.created_at))
    .map((s, index) => ({ member: { ...sessionMember(s, "worker"), label: t("team.worker", { n: index + 1 }), ordinal: index + 1 }, at: s.created_at }));
  const tasks = groupTranscript(leadItems).filter(b => b.kind === "task")
    .sort((a, b) => a.item.seq - b.item.seq)
    .map(b => ({ member: { key: `task:${b.id}`, kind: "subagent", label: b.agentType ?? "team.subagent", title: b.description,
      taskId: b.id, needsYou: false, status: b.status === "completed" ? "done" : b.status } satisfies Member, at: b.item.at }));
  const rank = (m: Member) => m.needsYou ? 0 : m.status === "running" ? 1 : 2;
  const rest = [...workers, ...tasks].sort((a, b) => rank(a.member) - rank(b.member) || a.at.localeCompare(b.at));
  const head = sessionMember(lead, "lead");
  if (view?.spawn_requests.length) { head.needsYou = true; head.status = "needs"; }
  const queued = [...(view?.queued ?? [])].sort((a, b) => a.position - b.position)
    .map((q, index): Member => ({ key: `queued:${q.queue_id}`, kind: "queued", label: t("team.worker", { n: workers.length + index + 1 }),
      title: q.title, queued: q, needsYou: false, status: "queued" }));
  return [head, ...rest.map(entry => entry.member), ...queued];
}
