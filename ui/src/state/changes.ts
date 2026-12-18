import { create } from "zustand";
import type { GitStatus } from "../bindings/GitStatus";
import type { CommitResult } from "../bindings/CommitResult";
import type { Api } from "../ipc/api";
import { describeError, type DescribedError } from "../ipc/errorText";
import { resetters } from "./registry";
import { useSessions } from "./sessions";
import { t } from "../i18n";

/** Debounce file events and turn completion before refreshing the list (S-CG-4). */
const REFRESH_AFTER_MS = 1000;
const POLL_MS = 2000;
const DEADLINE_MS = 5000;

/** What the app knows about one session's worktree: its `git status`, and what is going on with it. */
export type ChangesEntry = { status: GitStatus | null; error: DescribedError | null; writeIssue: DescribedError | null; loading: boolean; busy: boolean; commandFailed?: boolean; stale?: boolean };

type ChangesState = {
  bySession: Record<string, ChangesEntry | undefined>;
  /** `git status` of the session's worktree. A failure is the entry's `error`, not a throw. */
  load(api: Api, id: string, options?: { manual: boolean }): Promise<void>;
  /** Runs one Git command and keeps its status when included. Rejects with Git's message. */
  run<T extends GitStatus | CommitResult | void>(id: string, command: () => Promise<T>): Promise<T>;
  fail(id: string, error: DescribedError | null): void;
  reset(): void;
};

// Which request may still change a session's entry: every status request and every git command takes a new token, so a
// slow answer that was overtaken (by a click, or by a newer refresh) is dropped instead of undoing it.
const latest = new Map<string, symbol>();
// A timed-out IPC read still runs; only an explicit refresh may supersede it.
const inFlight = new Map<string, symbol>();
const next = (id: string) => {
  const n = Symbol(id);
  latest.set(id, n);
  return n;
};

function validStatus(value: GitStatus): boolean {
  return Boolean(value && typeof value.branch === "string" &&
    (value.upstream === null || typeof value.upstream === "string") &&
    Number.isSafeInteger(value.ahead) && value.ahead >= 0 && Number.isSafeInteger(value.behind) && value.behind >= 0 &&
    Array.isArray(value.files) && value.files.every(file => file && typeof file.path === "string" && file.path !== "" &&
      typeof file.index === "string" && /^[.MADRCUT?!]$/.test(file.index) &&
      typeof file.worktree === "string" && /^[.MADRCUT?!]$/.test(file.worktree) &&
      (file.renamed_from === null || typeof file.renamed_from === "string")) &&
    (value.review === undefined || (value.review && typeof value.review.tree === "string" &&
      (value.review.head === null || typeof value.review.head === "string") &&
      (value.review.branch_ref === null || typeof value.review.branch_ref === "string"))));
}

/** Who wants a session's changes kept fresh: one status request and one timer for all of them, however many views there are. */
const watching = new Map<string, { views: number; stop(): void }>();

/** What a session that was never asked about has. One object, so a selector that returns it does not re-render. */
export const EMPTY_ENTRY: ChangesEntry = { status: null, error: null, writeIssue: null, loading: false, busy: false };

/**
 * The Details pane's Changes tab, the tab's count and the diff in the main area all read the same status, so it lives
 * here: per session, kept while the app runs (a stale list is replaced by the load that every view starts with).
 */
export const useChanges = create<ChangesState>()((set, get) => {
  const patch = (id: string, change: Partial<ChangesEntry>) =>
    set(s => ({ bySession: { ...s.bySession, [id]: { ...(s.bySession[id] ?? EMPTY_ENTRY), ...change } } }));
  return {
    bySession: {},
    load: async (api, id, options) => {
      const entry = get().bySession[id];
      if (entry?.busy || ((inFlight.has(id) || entry?.loading || entry?.writeIssue) && !options?.manual)) return;
      const mine = next(id);
      inFlight.set(id, mine);
      let deadline: ReturnType<typeof setTimeout> | undefined;
      patch(id, { loading: true });
      try {
        const status = await Promise.race([
          (async () => {
            try { return await api.gitStatus(id); }
            finally { if (inFlight.get(id) === mine) inFlight.delete(id); }
          })(),
          new Promise<never>((_, reject) => {
            deadline = setTimeout(() => reject(new Error("[timeout] " + t("m39b.changes.refreshTimeout"))), DEADLINE_MS);
          }),
        ]);
        if (!validStatus(status)) throw new Error("[invalid] " + t("m39b.changes.invalidStatus"));
        if (mine === latest.get(id)) patch(id, { status, error: null, writeIssue: null, commandFailed: false, stale: false });
      } catch (e) {
        if (mine === latest.get(id)) patch(id, { error: describeError(e), commandFailed: false, stale: true });
      } finally {
        clearTimeout(deadline);
        if (mine === latest.get(id)) patch(id, { loading: false });
      }
    },
    run: async (id, command) => {
      const entry = get().bySession[id];
      if (entry?.writeIssue) throw new Error("[" + entry.writeIssue.code + "] " + entry.writeIssue.detail);
      if (entry?.busy) throw new Error("[conflict] A Git change is already in progress");
      next(id); // an older status request is stale from now on
      patch(id, { busy: true, loading: false });
      try {
        const result = await command();
        next(id); // and so is one that started while this ran
        patch(id, {
          ...(result && "files" in result ? { status: result } : {}),
          error: null, writeIssue: null, loading: false, commandFailed: false,
        });
        return result;
      } catch (e) {
        const failure = describeError(e);
        if (failure.code === "remote_commit_uncertain" || failure.code === "remote_commit_undo_uncertain" ||
            failure.code === "remote_index_write_uncertain" || failure.code === "git_changes_refresh_failed") {
          patch(id, { error: null, writeIssue: failure, commandFailed: false });
        }
        throw e;
      } finally {
        patch(id, { busy: false });
      }
    },
    fail: (id, error) => patch(id, { error, commandFailed: error !== null }),
    reset: () => {
      for (const { stop } of watching.values()) stop();
      watching.clear();
      latest.clear();
      inFlight.clear();
      set({ bySession: {} });
    },
  };
});

resetters.push(() => useChanges.getState().reset());

/**
 * Keep local changes fresh while a view needs them (S-CG-4): load now, every two seconds, and one second after a file
 * change or turn completion. Remote status needs explicit refresh. Views share reads; hiding or releasing the last
 * view invalidates pending replies. Call the returned function to release a view.
 */
export function watchChanges(api: Api, id: string): () => void {
  let entry = watching.get(id);
  if (!entry) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let windowVisible = true;
    const remote = () => {
      const session = useSessions.getState().byId[id];
      return session !== undefined && session.host_id !== "local";
    };
    const refresh = () => {
      clearTimeout(timer);
      if (!windowVisible || document.visibilityState === "hidden") return;
      if (remote()) {
        useChanges.setState(s => s.bySession[id]?.stale ? s :
          { bySession: { ...s.bySession, [id]: { ...(s.bySession[id] ?? EMPTY_ENTRY), stale: true } } });
      } else void useChanges.getState().load(api, id);
    };
    const invalidate = () => {
      next(id);
      inFlight.delete(id);
      useChanges.setState(s => s.bySession[id]?.loading
        ? { bySession: { ...s.bySession, [id]: { ...s.bySession[id]!, loading: false, stale: true } } }
        : s);
    };
    const visibility = () => {
      if (!windowVisible || document.visibilityState === "hidden") { clearTimeout(timer); invalidate(); }
      else refresh();
    };
    refresh();
    const poll = setInterval(refresh, POLL_MS);
    document.addEventListener("visibilitychange", visibility);
    const offWindow = api.on("window-visible", visible => { windowVisible = visible; visibility(); });
    const off = api.on("transcript-appended", ({ session_id, item }) => {
      if (!windowVisible || remote() || document.visibilityState === "hidden" || session_id !== id ||
          (item.event.type !== "file_changed" && item.event.type !== "turn_completed")) return;
      clearTimeout(timer);
      timer = setTimeout(refresh, REFRESH_AFTER_MS);
    });
    entry = {
      views: 0,
      stop: () => {
        off();
        offWindow();
        clearTimeout(timer);
        clearInterval(poll);
        document.removeEventListener("visibilitychange", visibility);
        invalidate();
      },
    };
    watching.set(id, entry);
  }
  const mine = entry;
  mine.views++;
  let released = false;
  return () => {
    if (released) return;
    released = true;
    if (--mine.views > 0) return;
    mine.stop();
    if (watching.get(id) === mine) watching.delete(id);
  };
}
