import { create } from "zustand";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { SidebarPrefs } from "../bindings/SidebarPrefs";
import { t } from "../i18n";
import type { Api } from "../ipc/api";
import { isTerminalHostForeignLogon } from "../ipc/errorText";
import { resetters } from "./registry";

export const UI_SCALES: readonly number[] = [80, 90, 100, 110, 125, 150];

export type LoadState = "loading" | "ready" | "error";
type Preferences = Pick<SettingsPatch, "theme" | "language"> & { sidebar?: Partial<SidebarPrefs> };
type SettingsState = {
  /** `null` until the app has read them (`App` does, before it shows anything). */
  settings: Settings | null;
  loadState: LoadState;
  load(api: Api): Promise<Settings>;
  set(settings: Settings): void;
  reset(): void;
};

let reading: Promise<Settings> | undefined;
let writing = Promise.resolve();
let pending: Preferences = {};
let generation = 0;

/**
 * The saved settings, for the components that show them (the Create dialog's defaults, the sidebar's list
 * options, the chat header's agent pill). `App` fills it and `settings-changed` keeps it current (state/wire.ts);
 * a component that changes a setting calls `Api.settingsSet`, never this store.
 */
export const useSettings = create<SettingsState>()((set, get) => ({
  settings: null,
  loadState: "loading",
  load: api => {
    if (reading) return reading;
    const scope = generation;
    set({ loadState: "loading" });
    reading = api.settingsGet().then(async settings => {
      if (scope !== generation) return settings;
      set({ settings, loadState: "ready" });
      await writePreferences(api, settings).catch(() => undefined);
      return get().settings ?? settings;
    }, error => {
      if (scope === generation) set({ loadState: "error" });
      throw error;
    }).finally(() => { if (scope === generation) reading = undefined; });
    return reading;
  },
  set: settings => set({ settings }),
  reset: () => {
    generation += 1;
    reading = undefined;
    writing = Promise.resolve();
    pending = {};
    set({ settings: null, loadState: "loading" });
  },
}));

resetters.push(() => useSettings.getState().reset());

/** What the sidebar lists by until the settings arrive: the Rust `SidebarPrefs::default()`. */
export const DEFAULT_SIDEBAR: SidebarPrefs = { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false, hosts_collapsed: false };

/** The app provider guards whole-block callers. Only the leaf preferences below are safe to replay. */
export function withSettingsLoadGate(api: Api): Api {
  const writes = new Set<PropertyKey>([
    "settingsSet", "keybindingsReload", "backgroundImport", "backgroundClear", "cleanupConfirmRules", "cleanupRun",
  ] satisfies (keyof Api)[]);
  const settingsGet: Api["settingsGet"] = async () => {
    const scope = generation;
    try { return await api.settingsGet(); }
    catch (error) {
      if (scope === generation) useSettings.setState({ loadState: "error" });
      if (isTerminalHostForeignLogon(error)) throw error;
      throw new Error(t("m33.loadBeforeSave"));
    }
  };
  return new Proxy(api, {
    get(target, key, receiver) {
      if (key === "settingsGet") return settingsGet;
      const method = Reflect.get(target, key, receiver);
      if (!writes.has(key)) return method;
      return async (...args: unknown[]) => {
        if (useSettings.getState().loadState !== "ready") throw new Error(t("m33.loadBeforeSave"));
        return Reflect.apply(method, receiver, args);
      };
    },
  });
}

function mergePreferences(before: Preferences, after: Preferences): Preferences {
  const next = { ...before, ...after };
  if (before.sidebar || after.sidebar) next.sidebar = { ...before.sidebar, ...after.sidebar };
  return next;
}

function writePreferences(api: Api, fresh?: Settings): Promise<void> {
  const scope = generation;
  const write = writing.then(async () => {
    if (scope !== generation || useSettings.getState().loadState !== "ready" || !Object.keys(pending).length) return;
    const edits = pending;
    pending = {};
    const { sidebar, ...patch } = edits;
    try {
      let next: SettingsPatch = patch;
      if (sidebar) {
        // Sidebar is stored whole. Keep preferences changed in another window since startup.
        const current = fresh ?? await api.settingsGet().catch(error => {
          if (scope === generation) useSettings.setState({ loadState: "error" });
          throw error;
        });
        if (scope !== generation) return;
        next = { ...patch, sidebar: { ...current.sidebar, ...sidebar } };
      }
      if (useSettings.getState().loadState !== "ready") throw new Error(t("m33.loadBeforeSave"));
      const saved = await api.settingsSet(next);
      if (scope === generation) useSettings.getState().set(saved);
    } catch (error) {
      if (scope === generation) pending = mergePreferences(edits, pending);
      throw error;
    }
  });
  writing = write.catch(() => undefined);
  return write;
}

export function savePreferences(api: Api, patch: Preferences): Promise<void> {
  pending = mergePreferences(pending, patch);
  const state = useSettings.getState();
  if (state.loadState === "ready") return writePreferences(api);
  if (state.loadState === "loading" && !reading) return state.load(api).then(() => undefined);
  return Promise.resolve();
}

/** Save only the supplied sidebar fields after reading the saved block. */
export function saveSidebarPrefs(api: Api, patch: Partial<SidebarPrefs>): Promise<void> {
  return savePreferences(api, { sidebar: patch });
}
