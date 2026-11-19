import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";

export type NeedItem = { sessionId: string; projectId: string; kind: "permission" | "question" | "error" | "spawn"; requestId?: string; risky?: boolean };

/** App-wide requests and failures; an unread finished turn is not a request. */
export function needsQueue(sessions: Session[], peeks: Record<string, SessionPeek>): NeedItem[] {
  return sessions
    .filter(s => s.state === "needs_permission" || s.state === "error")
    .sort((a, b) => a.updated_at.localeCompare(b.updated_at) || a.id.localeCompare(b.id))
    .map(s => {
      const base = { sessionId: s.id, projectId: s.project_id };
      if (s.state === "error") return { ...base, kind: "error" };
      const permission = peeks[s.id]?.pending_permission;
      return permission ? { ...base, kind: "permission", requestId: permission.request_id } : { ...base, kind: "question" };
    });
}
