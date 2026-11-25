import type { Session } from "../../bindings/Session";

/** A remote terminal is a tmux session the app owns (S-VM-11); team workers' terminals are not. */
export const isTmuxTerminal = (s: Session) => s.mode === "terminal" && s.host_id !== "local" && !s.team;

/** The first press of Xoá lịch sử cuộn from outside the terminal (the session menu): each mounted tmux view registers. */
export const clearRequests = new Map<string, () => void>();
export function requestClearHistory(id: string): boolean {
  const press = clearRequests.get(id);
  press?.();
  return !!press;
}
