import { create } from "zustand";
import type { Language } from "../bindings/Language";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { Theme } from "../bindings/Theme";
import { currentApi } from "../ipc/context";
import { resetters } from "./registry";

export type View = "chat" | "grid" | "settings";
/** Dialogs opened through `openDialog`; later milestones add kinds. */
export type Dialog = { kind: "addProject"; returnTo?: "createWorktree" };
export type CreatePrefill = { name?: string; projectId?: string; parentId?: string };
export type CreateDialog = { open: boolean } & CreatePrefill;

type UiData = {
  view: View;
  currentSessionId: string | null;
  sidebarCollapsed: boolean;
  hostFilter: string | null;
  theme: Theme;
  language: Language;
  paletteOpen: boolean;
  detailsOpen: boolean;
  dialog: Dialog | null;
  createDialog: CreateDialog;
  settingsSection: string | null;
  /** Projects whose row is expanded in the sidebar. */
  openProjects: Set<string>;
  /** Projects that show their finished sessions even when `settings.sidebar.show_done` is off. */
  showDoneProjects: Set<string>;
};

type UiState = UiData & {
  setView(view: View): void;
  openSession(id: string): void;
  /** Collapse or expand the sidebar and save the choice in `settings.sidebar.collapsed`. */
  setSidebarCollapsed(collapsed: boolean): void;
  setHostFilter(hostId: string | null): void;
  /** Change the theme and save it. */
  setTheme(theme: Theme): void;
  /** Change the interface language and save it. (`i18n.setLanguage` only switches the display.) */
  setLanguage(language: Language): void;
  setPaletteOpen(open: boolean): void;
  setDetailsOpen(open: boolean): void;
  openDialog(dialog: Dialog): void;
  closeDialog(): void;
  openCreate(prefill?: CreatePrefill): void;
  closeCreate(): void;
  openSettings(section?: string): void;
  toggleProject(id: string): void;
  toggleShowDone(id: string): void;
  reset(): void;
};

const initial = (): UiData => ({
  view: "chat",
  currentSessionId: null,
  sidebarCollapsed: false,
  hostFilter: null,
  theme: "system",
  language: "vi",
  paletteOpen: false,
  detailsOpen: false,
  dialog: null,
  createDialog: { open: false },
  settingsSection: null,
  openProjects: new Set(),
  showDoneProjects: new Set(),
});

function toggled(set: Set<string>, id: string): Set<string> {
  const next = new Set(set);
  if (!next.delete(id)) next.add(id);
  return next;
}

/** Saving a preference must not break the UI: the choice still applies for this run if it fails. */
function save(patch: SettingsPatch): void {
  currentApi()
    .settingsSet(patch)
    .catch(e => console.error("could not save the setting", patch, e));
}

export const useUi = create<UiState>()((set) => ({
  ...initial(),
  setView: view => set({ view }),
  openSession: id => set({ currentSessionId: id, view: "chat" }),
  setSidebarCollapsed: collapsed => {
    set({ sidebarCollapsed: collapsed });
    // `settings.sidebar` is saved whole, so start from what is stored now: it also holds the M2 list options.
    const api = currentApi();
    api
      .settingsGet()
      .then(s => api.settingsSet({ sidebar: { ...s.sidebar, collapsed } }))
      .catch(e => console.error("could not save the sidebar state", e));
  },
  setHostFilter: hostFilter => set({ hostFilter }),
  setTheme: theme => {
    set({ theme });
    save({ theme });
  },
  setLanguage: language => {
    set({ language });
    save({ language });
  },
  setPaletteOpen: paletteOpen => set({ paletteOpen }),
  setDetailsOpen: detailsOpen => set({ detailsOpen }),
  openDialog: dialog => set({ dialog }),
  closeDialog: () => set({ dialog: null }),
  openCreate: prefill => set({ createDialog: { open: true, ...prefill } }),
  closeCreate: () => set({ createDialog: { open: false } }),
  openSettings: section => set({ view: "settings", settingsSection: section ?? null }),
  toggleProject: id => set(s => ({ openProjects: toggled(s.openProjects, id) })),
  toggleShowDone: id => set(s => ({ showDoneProjects: toggled(s.showDoneProjects, id) })),
  // Theme and language are the user's saved preferences, not session state: a test picks the
  // language in `beforeEach` (`setLanguage("en")`) and `renderWithApi` resets the stores after that.
  reset: () => set(s => ({ ...initial(), theme: s.theme, language: s.language })),
}));

resetters.push(() => useUi.getState().reset());
