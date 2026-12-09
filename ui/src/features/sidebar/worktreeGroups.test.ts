import { expect, test } from "vitest";
import type { Session } from "../../bindings/Session";
import { mkSession, mkWorktree } from "../../test/factories";
import { groupSessionsByWorktree, type SidebarEntry } from "./worktreeGroups";

const wt1 = mkWorktree({ id: "wt1" });
const agent = (id: string, created: string, partial: Partial<Session> = {}) =>
  mkSession({ id, worktree: wt1, created_at: `2026-12-09T${created}:00Z`, ...partial });
const shape = (entries: SidebarEntry[]) =>
  entries.map(e => e.kind === "session" ? e.session.id : `${e.worktreeId}:${e.sessions.map(s => s.id).join("+")}`);

// S-SB-6 (M27-T06b): one card per worktree, at the place of its first session in the list, its agents oldest first
test("two_sessions_of_one_worktree_are_one_card", () => {
  const list = [
    agent("codex", "09:30", { agent: "codex" }),
    mkSession({ id: "solo", worktree: mkWorktree({ id: "wt2" }) }),
    agent("claude", "09:00"),
  ];
  expect(shape(groupSessionsByWorktree(list))).toEqual(["wt1:claude+codex", "solo"]);
});

// S-SB-6
test("a_worktree_with_one_session_keeps_its_session_card", () => {
  const one = mkSession({ id: "one", worktree: mkWorktree({ id: "wt9" }) });
  const folder = mkSession({ id: "folder", worktree: null });
  const list = [one, agent("a", "09:00"), folder, agent("b", "09:30"), mkSession({ id: "other", worktree: null })];
  const entries = groupSessionsByWorktree(list);
  expect(entries[0]).toEqual({ kind: "session", session: one });
  expect(entries[2]).toEqual({ kind: "session", session: folder });
  expect(shape(entries)).toEqual(["one", "wt1:a+b", "folder", "other"]);
});

// S-SB-6: needs you > failed > working > done > idle; an unseen finished turn needs you too (status.ts)
test("the_card_state_rolls_up_needs_you_first", () => {
  const mark = (...states: Partial<Session>[]) => {
    const [entry] = groupSessionsByWorktree(states.map((s, i) => agent(`s${i}`, `0${i}:00`, s)));
    return entry?.kind === "worktree" ? entry.mark : entry?.kind;
  };
  expect(mark({ state: "working" }, { state: "needs_permission" }, { state: "error" })).toBe("attention");
  expect(mark({ state: "done" }, { state: "waiting_input", unread: true })).toBe("attention");
  expect(mark({ state: "working" }, { state: "error" })).toBe("fail");
  expect(mark({ state: "done" }, { state: "working" })).toBe("work");
  expect(mark({ state: "waiting_input" }, { state: "done" })).toBe("done");
  expect(mark({ state: "sleeping" }, { state: "waiting_input" })).toBe("idle");
});
