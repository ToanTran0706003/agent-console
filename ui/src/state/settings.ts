import { create } from "zustand";
import type { Settings } from "../bindings/Settings";
import type { SidebarPrefs } from "../bindings/SidebarPrefs";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

export const UI_SCALES: readonly number[] = [80, 90, 100, 110, 125, 150];

type SettingsState = {
  /** `null` until the app has read them (`App` does, before it shows anything). */
  settings: Settings | null;
  set(settings: Settings): void;
  reset(): void;
};

/**
 * The saved settings, for the components that show them (the Create dialog's defaults, the sidebar's list
 * options, the chat header's agent pill). `App` fills it and `settings-changed` keeps it current (state/wire.ts);
 * a component that changes a setting calls `Api.settingsSet`, never this store.
 */
export const useSettings = create<SettingsState>()(set => ({
  settings: null,
  set: settings => set({ settings }),
  reset: () => set({ settings: null }),
}));

resetters.push(() => useSettings.getState().reset());

/** What the sidebar lists by until the settings arrive: the Rust `SidebarPrefs::default()`. */
export const DEFAULT_SIDEBAR: SidebarPrefs = { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false, hosts_collapsed: false };

/**
 * Save part of `settings.sidebar`. The rest of it, including the rail's `collapsed` flag, is read fresh first, so a
 * stale copy cannot undo it (`settings.sidebar` is saved whole). The store follows from the result.
 */
export async function saveSidebarPrefs(api: Api, patch: Partial<SidebarPrefs>): Promise<void> {
  const current = await api.settingsGet();
  useSettings.getState().set(await api.settingsSet({ sidebar: { ...current.sidebar, ...patch } }));
}
