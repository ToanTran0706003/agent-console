import { create } from "zustand";
import type { FileEntry } from "../bindings/FileEntry";
import type { Api } from "../ipc/api";
import { describeError, type DescribedError } from "../ipc/errorText";
import { resetters } from "./registry";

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
  refresh(api: Api, id: string): Promise<void>;
  reset(): void;
};

/** How many folders one click opens down a chain of folders that hold only a folder (S-DT-10): a tree cannot make the tab read without end. */
const MAX_CHAIN = 32;
/** Bumped when the store is reset: a read that was on its way then belongs to state that is gone, and must not bring it back. */
let epoch = 0;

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
            return { dir, error: describeError(e) };
          }
        }),
      );
      if (latestRefresh.get(id) !== request) return;
      latestRefresh.delete(id);
      patch(id, entry => {
        const dirs = { ...entry.dirs };
        let open = entry.open;
        let error: DescribedError | null = null;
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
      epoch++;
      latestRefresh.clear();
      set({ bySession: {} });
    },
  };
});

resetters.push(() => useFiles.getState().reset());
