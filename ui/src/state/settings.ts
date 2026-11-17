import { create } from "zustand";
import type { Settings } from "../bindings/Settings";
import { resetters } from "./registry";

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
