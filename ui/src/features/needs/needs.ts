import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { needsYou } from "../sidebar/status";

export type NeedItem = { sessionId: string; projectId: string; kind: "permission" | "question" | "error" | "reply" | "spawn"; requestId?: string; risky?: boolean };

/** App-wide sessions that need the user, including unread finished turns. */
export function needsQueue(sessions: Session[], peeks: Record<string, SessionPeek>): NeedItem[] {
  return sessions
    .filter(needsYou)
    .sort((a, b) => a.updated_at.localeCompare(b.updated_at) || a.id.localeCompare(b.id))
    .map(s => {
      const base = { sessionId: s.id, projectId: s.project_id };
      if (s.state === "error") return { ...base, kind: "error" };
      if (s.state === "waiting_input") return { ...base, kind: "reply" };
      const permission = peeks[s.id]?.pending_permission;
      return permission ? { ...base, kind: "permission", requestId: permission.request_id, risky: permission.risky } : { ...base, kind: "question" };
    });
}
