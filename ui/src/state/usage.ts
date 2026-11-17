import { create } from "zustand";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";
import type { Api } from "../ipc/api";
import { currentApi } from "../ipc/context";
import { resetters } from "./registry";

/** The key of one reading: an account has one per window (`five_hour`, `seven_day`…). */
export const usageKey = (s: Pick<UsageSnapshot, "account_id" | "window">) => `${s.account_id}|${s.window}`;

type UsageState = {
  byKey: Record<string, UsageSnapshot>;
  /** Reads every account's latest numbers from the core (the status bar does it when it appears). */
  load(): Promise<void>;
  /** Add or replace one reading: `usage-changed` ends here. */
  set(snapshot: UsageSnapshot): void;
  reset(): void;
};

export const useUsage = create<UsageState>()(set => ({
  byKey: {},
  load: async () => {
    const list = await currentApi().usageList();
    set({ byKey: Object.fromEntries(list.map(s => [usageKey(s), s])) });
  },
  set: s => set(state => ({ byKey: { ...state.byKey, [usageKey(s)]: s } })),
  reset: () => set({ byKey: {} }),
}));

resetters.push(() => useUsage.getState().reset());

/** Keep the store in step with the core: `usage-changed` replaces the reading of that account and window. */
export function subscribeUsage(api: Api): () => void {
  return api.on("usage-changed", s => useUsage.getState().set(s));
}
