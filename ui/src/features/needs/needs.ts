import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import type { SpawnRequest } from "../../bindings/SpawnRequest";
import { needsYou } from "../sidebar/status";

export type NeedItem = { sessionId: string; projectId: string; kind: "permission" | "question" | "error" | "reply" | "spawn"; requestId?: string; risky?: boolean };

/** The leads of `requests` that are known sessions: a request whose lead is gone has nobody to ask for (and no project to show). */
function askedBy(sessions: Session[], requests: SpawnRequest[]): { request: SpawnRequest; lead: Session }[] {
  const byId = new Map(sessions.map(s => [s.id, s]));
  return requests.flatMap(request => { const lead = byId.get(request.lead_id); return lead ? [{ request, lead }] : []; });
}

/**
 * App-wide things that need the user: sessions (unread finished turns included), oldest first, then the leads' spawn
 * requests in the order the core holds them (a request has no time of its own). A spawn item stands for its lead's project.
 */
export function needsQueue(sessions: Session[], peeks: Record<string, SessionPeek>, requests: SpawnRequest[] = []): NeedItem[] {
  const items: NeedItem[] = sessions
    .filter(needsYou)
    .sort((a, b) => a.updated_at.localeCompare(b.updated_at) || a.id.localeCompare(b.id))
    .map(s => {
      const base = { sessionId: s.id, projectId: s.project_id };
      if (s.state === "error") return { ...base, kind: "error" };
      if (s.state === "waiting_input") return { ...base, kind: "reply" };
      const permission = peeks[s.id]?.pending_permission;
      return permission ? { ...base, kind: "permission", requestId: permission.request_id, risky: permission.risky } : { ...base, kind: "question" };
    });
  return [...items, ...askedBy(sessions, requests).map(({ request, lead }): NeedItem => ({ sessionId: lead.id, projectId: lead.project_id, kind: "spawn", requestId: request.request_id }))];
}

/** How many items `needsQueue` lists: the title bar's trigger and the status bar read this one number. */
export function needsCount(sessions: Session[], requests: SpawnRequest[]): number {
  return sessions.filter(needsYou).length + askedBy(sessions, requests).length;
}
