import type { Session } from "../../bindings/Session";
import { statusVisual, type StatusVisual } from "./status";

export type SidebarEntry =
  | { kind: "session"; session: Session }
  | { kind: "worktree"; worktreeId: string; sessions: Session[]; mark: StatusVisual };

/**
 * A worktree card's state (M27-T06b): needs you > failed > working > done > idle, as the reference's rollup
 * (shared/worktree/row-display/worktree-status-rollup.ts:71-105). "Needs you" is ours: it also covers an unseen finished
 * turn and a lost host (status.ts:20-23).
 */
export const ROLLUP: readonly StatusVisual[] = ["attention", "fail", "work", "done", "idle"];

export function workspaceKey(session: Session, folderProjectIds: ReadonlySet<string>): string {
  // Match the core even when this session has no tab in the workspace.
  return session.worktree ? `wt:${session.worktree.id}`
    : folderProjectIds.has(session.project_id) ? `dir:${session.project_id}@${session.host_id}` : `s:${session.id}`;
}

/** Sessions that share a worktree become one entry, oldest session first; a worktree with one session stays a session entry. */
export function groupSessionsByWorktree(sessions: Session[]): SidebarEntry[] {
  const shared = new Map<string, Session[]>();
  for (const s of sessions) if (s.worktree) shared.set(s.worktree.id, [...(shared.get(s.worktree.id) ?? []), s]);
  const out: SidebarEntry[] = [];
  for (const session of sessions) {
    const id = session.worktree?.id;
    const group = id === undefined ? undefined : shared.get(id);
    if (!group || group.length < 2) out.push({ kind: "session", session });
    else if (group[0] === session) {
      // the card takes the place of its first session in the list (the list's order), its agents oldest first
      const oldest = [...group].sort((a, b) => Date.parse(a.created_at) - Date.parse(b.created_at));
      const visuals = new Set(oldest.map(statusVisual));
      out.push({ kind: "worktree", worktreeId: id!, sessions: oldest, mark: ROLLUP.find(v => visuals.has(v))! });
    }
  }
  return out;
}
