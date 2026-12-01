import { create } from "zustand";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

// S-SH-4 (M20-T27): the open tabs of the title bar. RED stage: the shape of the store, no behaviour yet.

type TabsData = {
  /** The open tabs, in the order of the strip. */
  tabs: string[];
  /** The same ids, the most recently used first (Ctrl Tab). Not saved. */
  recent: string[];
  /** The core's copy has been read. */
  loaded: boolean;
};

type TabsStore = TabsData & {
  load(api: Api): Promise<string | null>;
  open(id: string): void;
  close(id: string): string | null;
  remove(id: string): void;
  save(focused: string | null): void;
  reset(): void;
};

const initial = (): TabsData => ({ tabs: [], recent: [], loaded: false });

export const useTabs = create<TabsStore>()(set => ({
  ...initial(),
  load: async () => null,
  open: () => {},
  close: () => null,
  remove: () => {},
  save: () => {},
  reset: () => set(initial()),
}));

resetters.push(() => useTabs.getState().reset());
