import type { Session } from "../../bindings/Session";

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
