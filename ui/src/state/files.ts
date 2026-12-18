import { create } from "zustand";
import type { FileEntry } from "../bindings/FileEntry";
import type { Api } from "../ipc/api";
import { describeError, type DescribedError } from "../ipc/errorText";
import { resetters } from "./registry";
import { useSessions } from "./sessions";
import { t } from "../i18n";

/** What the Files tab knows of one session's folder: the folders it has read (by path, "" is the root), which are open, and what went wrong. */
export type FilesEntry = { dirs: Record<string, FileEntry[] | undefined>; open: Set<string>; error: DescribedError | null; failedDir?: string; refreshing?: boolean };

/** What a session that was never asked about has. One object, so a selector that returns it does not re-render. */
export const EMPTY_FILES: FilesEntry = { dirs: {}, open: new Set(), error: null };

type FilesState = {
  bySession: Record<string, FilesEntry | undefined>;
  /**
   * Opens the folder `dir` (reading it the first time), or shuts it. A folder that cannot be read stays shut and its reason
   * is the entry's `error`. A folder whose only entry is a folder opens that one too, and so on down, so that the merged row
   * the tree shows for such a chain (S-DT-10) has the entries of its deepest folder under it at once.
   */
  toggle(api: Api, id: string, dir: string): Promise<void>;
  /** Shuts every open folder of the session. What was read stays read. */
  collapseAll(id: string): void;
  /** Reads the root again and every folder read before, open or not. A folder that is gone is forgotten quietly; the root failing is the entry's `error`. */
  refresh(api: Api, id: string, options?: { coalesce: boolean }): Promise<void>;
  reset(): void;
};

/** How many folders one click opens down a chain of folders that hold only a folder (S-DT-10): a tree cannot make the tab read without end. */
const MAX_CHAIN = 32;
/** Bumped when the store is reset: a read that was on its way then belongs to state that is gone, and must not bring it back. */
let epoch = 0;
const latestRefresh = new Map<string, symbol>();
// A timed-out IPC read still runs; only an explicit refresh may supersede it.
const inFlight = new Map<string, { request: symbol; remaining: number }>();
const watching = new Map<string, { views: number; stop(): void }>();

function validEntries(entries: FileEntry[]): boolean {
  return Array.isArray(entries) && entries.every(entry => entry && typeof entry.name === "string" &&
    typeof entry.path === "string" && (entry.kind === "file" || entry.kind === "dir") && typeof entry.ignored === "boolean");
}

const without = (set: ReadonlySet<string>, item: string) => new Set([...set].filter(x => x !== item));

/**
 * The Files tab's folders live here, per session and for as long as the app runs, so that changing tab or session does not
 * make the user open them again. A folder is read when it is first opened and whenever the tab refreshes.
 */
export const useFiles = create<FilesState>()((set, get) => {
  const patch = (id: string, change: (entry: FilesEntry) => Partial<FilesEntry>) =>
    set(s => {
      const entry = s.bySession[id] ?? EMPTY_FILES;
      return { bySession: { ...s.bySession, [id]: { ...entry, ...change(entry) } } };
    });
  return {
    bySession: {},
    toggle: async (api, id, dir) => {
      const entry = get().bySession[id] ?? EMPTY_FILES;
      if (entry.open.has(dir)) return patch(id, e => ({ open: without(e.open, dir) }));
      const run = epoch;
      const chain = [dir]; // the folders this click opened, the clicked one first: it goes on only while all of them stay open
      for (;;) {
        const here = chain.at(-1)!;
        patch(id, e => ({ open: new Set(e.open).add(here) }));
        if (get().bySession[id]?.dirs[here] === undefined) {
          try {
            const entries = await api.filesList(id, here);
            if (run !== epoch) return;
            patch(id, e => ({ dirs: { ...e.dirs, [here]: entries }, error: null, failedDir: undefined }));
          } catch (e) {
            if (run !== epoch) return;
            patch(id, entry => ({ open: without(entry.open, here), error: describeError(e), failedDir: here }));
            return;
          }
        }
        // ponytail: counts the entries as the core listed them; with ignored entries hidden (Settings) a chain the tree shows
        // merged may need one more click. Pass the setting in if that shows up.
        const now = get().bySession[id];
        const only = now?.dirs[here];
        if (!now || !chain.every(d => now.open.has(d)) || chain.length >= MAX_CHAIN) return;
        if (only?.length !== 1 || only[0]!.kind !== "dir" || now.open.has(only[0]!.path)) return;
        chain.push(only[0]!.path);
      }
    },
    collapseAll: id => {
      if (get().bySession[id]?.open.size) patch(id, () => ({ open: new Set() }));
    },
    refresh: async (api, id, options) => {
      if (options?.coalesce && (inFlight.has(id) || get().bySession[id]?.refreshing)) return;
      const request = Symbol();
      latestRefresh.set(id, request);
      const loaded = Object.keys(get().bySession[id]?.dirs ?? {}).filter(dir => dir !== "");
      inFlight.set(id, { request, remaining: loaded.length + 1 });
      patch(id, () => ({ refreshing: true }));
      let deadline: ReturnType<typeof setTimeout> | undefined;
      const timeout = new Promise<never>((_, reject) => {
        deadline = setTimeout(() => reject(new Error("[timeout] " + t("m39b.files.refreshTimeout"))), 5000);
      });
      const answers = await Promise.all(
        ["", ...loaded].map(async dir => {
          try {
            const read = (async () => {
              try { return await api.filesList(id, dir); }
              finally {
                const pending = inFlight.get(id);
                if (pending?.request === request && --pending.remaining === 0) inFlight.delete(id);
              }
            })();
            const entries = await Promise.race([read, timeout]);
            if (!validEntries(entries)) throw new Error("[invalid] " + t("m39b.files.invalidList"));
            return { dir, entries };
          } catch (e) {
            return { dir, error: describeError(e) };
          }
        }),
      );
      clearTimeout(deadline);
      if (latestRefresh.get(id) !== request) return;
      latestRefresh.delete(id);
      patch(id, entry => {
        const dirs = { ...entry.dirs };
        let open = entry.open;
        let error: DescribedError | null = null;
        for (const answer of answers) {
          if ("entries" in answer) dirs[answer.dir] = answer.entries;
          else if (answer.dir === "") error = answer.error;
          else if (answer.error.code === "folder_missing" || answer.error.code === "not_found") {
            delete dirs[answer.dir];
            open = without(open, answer.dir);
          } else error ??= answer.error;
        }
        return { dirs, open, error, failedDir: undefined, refreshing: false };
      });
    },
    reset: () => {
      for (const entry of watching.values()) entry.stop();
      watching.clear();
      epoch++;
      latestRefresh.clear();
      inFlight.clear();
      set({ bySession: {} });
    },
  };
});

resetters.push(() => useFiles.getState().reset());

/** Coalesce local folder reads across visible explorers; remote folders need an explicit Retry. */
export function watchFiles(api: Api, id: string): () => void {
  let entry = watching.get(id);
  if (!entry) {
    let windowVisible = true;
    const invalidate = () => {
      latestRefresh.delete(id);
      inFlight.delete(id);
      useFiles.setState(s => s.bySession[id]?.refreshing
        ? { bySession: { ...s.bySession, [id]: { ...s.bySession[id]!, refreshing: false } } }
        : s);
    };
    const refresh = () => {
      const session = useSessions.getState().byId[id];
      if (windowVisible && document.visibilityState !== "hidden" && (!session || session.host_id === "local")) {
        void useFiles.getState().refresh(api, id, { coalesce: true });
      }
    };
    const visibility = () => !windowVisible || document.visibilityState === "hidden" ? invalidate() : refresh();
    refresh();
    const timer = setInterval(refresh, 2000);
    document.addEventListener("visibilitychange", visibility);
    const offWindow = api.on("window-visible", visible => { windowVisible = visible; visibility(); });
    entry = { views: 0, stop: () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", visibility);
      offWindow();
      invalidate();
    } };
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
