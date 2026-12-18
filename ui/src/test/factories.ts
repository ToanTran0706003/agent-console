import type { Session } from "../bindings/Session";
import type { TeamView } from "../bindings/TeamView";
import type { QueuedWorker } from "../bindings/QueuedWorker";
import type { SpawnRequest } from "../bindings/SpawnRequest";
import type { Worktree } from "../bindings/Worktree";
import type { FakeApi } from "../ipc/fake";
import { noSwitch } from "../ipc/seed";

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
    switch: noSwitch(),
    ...partial,
  };
}

export function mkView(o: Partial<TeamView> = {}): TeamView {
  return { lead_id: "s-wait", roster_state: "current", running: 2, per_session_limit: 4, tokens_used: 0, token_budget: 0, budget_custom: false, paused: false, queued: [], spawn_requests: [], ...o };
}

export function mkQueued(o: Partial<QueuedWorker> = {}): QueuedWorker {
  return { queue_id: "q1", lead_id: "s-wait", handle: "w3", title: "Queued worker", agent: "claude", edit: false, position: 1, reason: "session_limit", ...o };
}

/**
 * Puts the fake's sessions `ids` in the worktree of the first one, so their tabs share one workspace (S-SH-4, M28-T07):
 * each seed session has a worktree of its own, so its tab is alone in its workspace.
 */
export function shareWorkspace(api: FakeApi, ids: string[]): void {
  const [first, ...rest] = ids.map(id => api.sessions.find(session => session.id === id)!);
  for (const session of rest) session.worktree = first!.worktree;
}

export function mkSpawn(o: Partial<SpawnRequest> = {}): SpawnRequest {
  return { request_id: "r1", lead_id: "s-wait", title: "Worker", agent: "claude", edit: false, task: "Review the changes", ...o };
}
