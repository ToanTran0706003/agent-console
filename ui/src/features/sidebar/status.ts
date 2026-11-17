import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import type { WorkStatus } from "../../bindings/WorkStatus";
import type { Key } from "../../i18n";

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

/** The i18n key of a state's label ("Working", "Needs permission"…): the text that goes with every status colour (S-GL-7). */
export function stateKey(state: SessionState): Key {
  return `state.${state}`;
}

/** The i18n key of a work status ("Todo", "In progress", "In review", "Done"). */
export function workStatusKey(status: WorkStatus): Key {
  return `workStatus.${status}`;
}
