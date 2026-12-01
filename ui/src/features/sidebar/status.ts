import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import type { SpawnRequest } from "../../bindings/SpawnRequest";
import type { WorkStatus } from "../../bindings/WorkStatus";
import type { Key, t as Translate } from "../../i18n";

/** The five looks a session's status icon can have (S-GL-7): amber spinner, orange, red, green, grey ring. */
export type StatusVisual = "work" | "attention" | "fail" | "done" | "idle";

/**
 * How a session looks in the sidebar, the header and the counts. A finished turn the user has not seen
 * (`waiting_input` while unread) needs them as much as a permission request does.
 */
export function statusVisual(s: Session): StatusVisual {
  switch (s.state) {
    case "working":
      return "work";
    case "needs_permission":
      return "attention";
    case "disconnected":
      return s.reconnect ? "idle" : "attention";
    case "waiting_input":
      return s.unread ? "attention" : "idle";
    case "error":
      return "fail";
    case "done":
      return "done";
    default:
      return "idle"; // starting, sleeping, exited
  }
}

/** Does the session wait for the user: a permission to answer, an unseen finished turn, or a failure? */
export const needsYou = (s: Session) => ["attention", "fail"].includes(statusVisual(s));

/** What a lead's card and pane say of its team: `n` workers, `m` of them waiting for the user (its own pending spawn requests included). */
export type TeamCounts = { n: number; m: number };

/**
 * The counts of the lead `leadId` (S-TEAM-14), read from EVERY session, not from the ones a list draws, so the sidebar and the
 * Split view always agree: n = its workers that are not done, m = those that need you plus its pending `requests`. The lead's own
 * state counts for nothing.
 */
export function teamCounts(sessions: Session[], leadId: string, requests: SpawnRequest[] = []): TeamCounts {
  const crew = sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId && s.state !== "done");
  return { n: crew.length, m: crew.filter(needsYou).length + requests.filter(r => r.lead_id === leadId).length };
}

/** "3 worker · 2 cần bạn", or "3 worker" when nobody waits; null for a lead with no worker and no request. One text for the card and the pane. */
export function teamLine(t: typeof Translate, { n, m }: TeamCounts): string | null {
  return n === 0 && m === 0 ? null : t(m > 0 ? "team.counts" : "team.countsQuiet", { n, m });
}

/** The i18n key of a state's label ("Working", "Needs permission"…): the text that goes with every status colour (S-GL-7). */
export function stateKey(state: SessionState): Key {
  return `state.${state}`;
}

/** The i18n key of a work status ("Todo", "In progress", "In review", "Done"). */
export function workStatusKey(status: WorkStatus): Key {
  return `workStatus.${status}`;
}
