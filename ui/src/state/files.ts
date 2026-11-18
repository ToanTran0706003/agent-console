import { create } from "zustand";
import type { FileEntry } from "../bindings/FileEntry";
import type { Api } from "../ipc/api";
import { errorText } from "../ipc/errorText";
import { resetters } from "./registry";

/** What the Files tab knows of one session's folder: the folders it has read (by path, "" is the root), which are open, and what went wrong. */
export type FilesEntry = { dirs: Record<string, FileEntry[] | undefined>; open: Set<string>; error: string | null; failedDir?: string; refreshing?: boolean };

/** What a session that was never asked about has. One object, so a selector that returns it does not re-render. */
export const EMPTY_FILES: FilesEntry = { dirs: {}, open: new Set(), error: null };

type FilesState = {
  bySession: Record<string, FilesEntry | undefined>;
  /** Opens the folder `dir` (reading it the first time), or shuts it. A folder that cannot be read stays shut and its reason is the entry's `error`. */
  toggle(api: Api, id: string, dir: string): Promise<void>;
  /** Reads the root again and every folder read before, open or not. A folder that is gone is forgotten quietly; the root failing is the entry's `error`. */
  refresh(api: Api, id: string): Promise<void>;
  reset(): void;
};

const without = (set: ReadonlySet<string>, item: string) => new Set([...set].filter(x => x !== item));

/**
 * The Files tab's folders live here, per session and for as long as the app runs, so that changing tab or session does not
 * make the user open them again. A folder is read when it is first opened and whenever the tab refreshes.
 */
export const useFiles = create<FilesState>()((set, get) => {
  const latestRefresh = new Map<string, symbol>();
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
      patch(id, e => ({ open: new Set(e.open).add(dir) }));
      if (entry.dirs[dir] !== undefined) return;
      try {
        const entries = await api.filesList(id, dir);
        patch(id, e => ({ dirs: { ...e.dirs, [dir]: entries }, error: null, failedDir: undefined }));
      } catch (e) {
        patch(id, entry => ({ open: without(entry.open, dir), error: errorText(e), failedDir: dir }));
      }
    },
    refresh: async (api, id) => {
      const request = Symbol();
      latestRefresh.set(id, request);
      const loaded = Object.keys(get().bySession[id]?.dirs ?? {}).filter(dir => dir !== "");
      patch(id, () => ({ refreshing: true }));
      const answers = await Promise.all(
        ["", ...loaded].map(async dir => {
          try {
            return { dir, entries: await api.filesList(id, dir) };
          } catch (e) {
            return { dir, error: errorText(e) };
          }
        }),
      );
      if (latestRefresh.get(id) !== request) return;
      latestRefresh.delete(id);
      patch(id, entry => {
        const dirs = { ...entry.dirs };
        let open = entry.open;
        let error: string | null = null;
        for (const answer of answers) {
          if ("entries" in answer) dirs[answer.dir] = answer.entries;
          else if (answer.dir === "") error = answer.error;
          else {
            delete dirs[answer.dir];
            open = without(open, answer.dir);
          }
        }
        return { dirs, open, error, failedDir: undefined, refreshing: false };
      });
    },
    reset: () => {
      latestRefresh.clear();
      set({ bySession: {} });
    },
  };
});

resetters.push(() => useFiles.getState().reset());
