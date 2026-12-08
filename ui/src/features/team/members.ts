import type { QueuedWorker } from "../../bindings/QueuedWorker";
import type { Session } from "../../bindings/Session";
import type { TeamView } from "../../bindings/TeamView";
import { t } from "../../i18n";
import { needsYou } from "../sidebar/status";

export type Member = { key: string; kind: "worker" | "queued"; label: string; title: string;
  sessionId?: string; needsYou: boolean; status: "running" | "waiting" | "needs" | "done" | "failed" | "stopped" | "queued";
  /** The n of "Worker n": a worker's place among its lead's workers by start time (a queued one is numbered after the started ones). */
  ordinal?: number;
  /** A worker that waits for a free slot has no session yet, only its place in the queue. */
  queued?: QueuedWorker };

function status(session: Session): Member["status"] {
  return session.state === "working" || session.state === "starting" ? "running"
    : session.state === "needs_permission" ? "needs" : session.state === "error" ? "failed"
    : session.state === "waiting_input" ? session.unread ? "needs" : "waiting"
    : session.state === "done" ? "done" : "stopped";
}

/**
 * The rows of a lead's worker list: the workers that need you first, then the running ones, then the rest, each group in
 * start order; the queued workers last, in the order of the queue. Labels use the current locale. Sub-agents are not
 * members: they stay in the lead's transcript (S-CH-12).
 */
export function buildMembers(lead: Session, sessions: Session[], view: TeamView | null): Member[] {
  const workers = sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === lead.id)
    .sort((a, b) => a.created_at.localeCompare(b.created_at))
    .map((s, index): Member => ({ key: s.id, kind: "worker", label: t("team.worker", { n: index + 1 }), title: s.title,
      sessionId: s.id, needsYou: needsYou(s), status: status(s), ordinal: index + 1 }));
  const rank = (m: Member) => m.needsYou ? 0 : m.status === "running" ? 1 : 2;
  const started = workers.map((m, index) => ({ m, index })).sort((a, b) => rank(a.m) - rank(b.m) || a.index - b.index).map(e => e.m);
  const queued = [...(view?.queued ?? [])].sort((a, b) => a.position - b.position)
    .map((q, index): Member => ({ key: `queued:${q.queue_id}`, kind: "queued", label: t("team.worker", { n: workers.length + index + 1 }),
      title: q.title, queued: q, needsYou: false, status: "queued" }));
  return [...started, ...queued];
}
