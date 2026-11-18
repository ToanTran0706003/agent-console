import type { Session } from "../bindings/Session";
import type { Worktree } from "../bindings/Worktree";

/** A worktree with sane defaults; a test names only the fields it cares about. */
export function mkWorktree(partial: Partial<Worktree> = {}): Worktree {
  return { id: "wt1", repo_id: "a-api", path: "C:\\code\\.worktrees\\api\\triton", branch: "me/triton", base_ref: "main", ...partial };
}

/** A session with sane defaults (a read, idle chat session of project `a` on the local host, no worktree). */
export function mkSession(partial: Partial<Session> = {}): Session {
  return {
    id: "s1",
    project_id: "a",
    worktree: null,
    cwd: "C:\\code\\.worktrees\\api\\triton",
    host_id: "local",
    account_id: null,
    parent_id: null,
    title: "triton",
    creature: "triton",
    auto_named: false,
    agent: "claude",
    mode: "chat",
    state: "waiting_input",
    work_status: "in_progress",
    note: "",
    pinned: false,
    ticket: null,
    unread: false,
    last_seen_seq: null,
    created_at: "2026-11-16T09:00:00Z",
    updated_at: "2026-11-16T09:00:00Z",
    permission_mode: "ask",
    model: null,
    effort: null,
    context_usage: null,
    cost_usd: null,
    ...partial,
  };
}
