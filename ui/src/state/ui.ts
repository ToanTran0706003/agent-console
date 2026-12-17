import { useEffect, useState } from "react";
import { create } from "zustand";
import type { AgentKind } from "../bindings/AgentKind";
import type { Language } from "../bindings/Language";
import type { Session } from "../bindings/Session";
import type { Settings } from "../bindings/Settings";
import type { TabRef } from "../bindings/TabRef";
import type { Theme } from "../bindings/Theme";
import { setLanguage as applyLanguage, useT, type UiLanguage } from "../i18n";
import type { Group, Selection } from "../features/changes/diff";
import { currentApi } from "../ipc/context";
import type { Api } from "../ipc/api";
import { describeError } from "../ipc/errorText";
import { clearFlash, flash } from "../ui/flash";
import { anyOpen } from "../ui/overlay";
import { resetters } from "./registry";
import { savePreferences, saveSidebarPrefs, useSettings, type LoadState } from "./settings";
import { useDbWorkspace } from "./dbWorkspace";
import { useSessions } from "./sessions";
import { itemTab, tabById, useTabs, type TabItem } from "./tabs";
import { useNav } from "./nav";
import { useTranscript } from "./transcript";
import { flushDrafts, hasPendingDraft, hydrateDraft } from "./unsent";

export type View = "chat" | "grid" | "db" | "settings";
export type GridTarget = "running" | "errors";
export type SettingsSection = string;
type PaletteMode = "all" | "files" | "contents";
export type SettingsTarget = { pane: string; sectionId?: string; intent?: string };
/** The tabs of the Details pane (user decision 17/11/2026): the session's facts, its git changes, and the files of its folder. */
export type DetailsTab = "details" | "changes" | "files";
/**
 * What the main area shows in place of the session's chat or terminal: one file's diff, opened from the Details pane's Changes
 * tab, or one file of the session's folder, opened from its Files tab or the palette, or (M27-T02) a terminal tab. Each is a tab
 * of the session's workspace (M28-T08): `viewer` is the file, diff or terminal tab on screen, and null while the session's own tab is.
 */
export type Viewer = ({ kind: "diff"; sessionId: string } & Selection) | { kind: "file"; sessionId: string; path: string }
  /** M27-T02: a terminal tab of the session's workspace, a shell in its folder. */
  | { kind: "terminal"; sessionId: string; tabId: string };

const GROUPS: Group[] = ["staged", "changes", "untracked"];
/**
 * The tab a viewer is: a file's target is its path, a diff's `<group>:<path>` (the group never holds a colon), a terminal's its
 * number (none once the tab is gone).
 */
export const viewerItem = (viewer: Viewer): TabItem =>
  viewer.kind === "file" ? { kind: "file", target: viewer.path }
    : viewer.kind === "diff" ? { kind: "diff", target: `${viewer.group}:${viewer.path}` }
    : { kind: "terminal", target: tabById(viewer.tabId)?.target ?? "" };
/** What a file, diff or terminal tab shows; a diff target without a known group reads as Changes. */
export function viewerOf(tab: TabRef): Viewer {
  if (tab.kind === "terminal") return { kind: "terminal", sessionId: tab.session_id, tabId: tab.id };
  const target = tab.target ?? "";
  if (tab.kind !== "diff") return { kind: "file", sessionId: tab.session_id, path: target };
  const colon = target.indexOf(":");
  const group = GROUPS.find(g => g === target.slice(0, colon)) ?? "changes";
  return { kind: "diff", sessionId: tab.session_id, group, path: target.slice(colon + 1) };
}
/** The path of a file or diff tab's file; none for any other tab. */
export function tabPath(tab: TabRef): string {
  const viewer = tab.kind === "session" ? null : viewerOf(tab);
  return viewer && viewer.kind !== "terminal" ? viewer.path : "";
}
/** The tab on screen, as `kind`, session and target joined by new lines: a file or diff tab, else the open session's own tab; none off the chat. */
export function shownTabKey(s: Pick<UiData, "view" | "currentSessionId" | "viewer">): string | null {
  if (s.view !== "chat" || s.currentSessionId === null) return null;
  // a viewer shows over its own session only (ChatView); the open session's own tab is on screen otherwise
  const item = s.viewer?.sessionId === s.currentSessionId ? viewerItem(s.viewer) : null;
  return `${item?.kind ?? "session"}\n${s.currentSessionId}\n${item?.target ?? ""}`;
}
export const tabKey = (tab: TabRef) => `${tab.kind}\n${tab.session_id}\n${tab.target ?? ""}`;
/** Dialogs opened through `openDialog`; later milestones add kinds. */
export type Dialog = { kind: "addProject"; returnTo?: "createWorktree" };
export type CreatePrefill = { name?: string; projectId?: string; parentId?: string; agent?: AgentKind };
export type CreateDialog = { open: boolean } & CreatePrefill;

type UiData = {
  view: View;
  gridTarget: { kind: GridTarget } | null;
  currentSessionId: string | null;
  selectedSessions: Set<string>;
  selectionAnchor: string | null;
  viewer: Viewer | null;
  sidebarCollapsed: boolean;
  sidebarNarrow: boolean;
  sidebarPinnedOpen: boolean;
  sidebarReveal: string | null;
  /** The open sidebar's width in px (S-SB-12), always within `SIDEBAR_WIDTH`; the 60 px rail ignores it. */
  sidebarWidth: number;
  sidebarWidthLoadState: LoadState;
  hostFilter: string | null;
  theme: Theme;
  /** Resolved display language; the saved choice can also follow Windows. */
  language: UiLanguage;
  languageSetting: Language;
  paletteOpen: boolean;
  paletteMode: PaletteMode;
  detailsOpen: boolean;
  detailsTab: DetailsTab;
  dialog: Dialog | null;
  createDialog: CreateDialog;
  settingsSection: SettingsSection | null;
  settingsTarget: SettingsTarget | null;
  settingsReturnView: Exclude<View, "settings">;
  /** Projects whose row is expanded in the sidebar. */
  openProjects: Set<string>;
  /** Projects showing more than the first ten sidebar sessions. */
  expandedSessionProjects: Set<string>;
  expandedProjectsLoadState: LoadState;
  /** Projects that show their finished sessions even when `settings.sidebar.show_done` is off. */
  showDoneProjects: Set<string>;
};

type UiState = UiData & {
  /** Switch the view. The session whose chat is on screen is the one the core keeps read: leaving the chat tells it so. */
  setView(view: View): void;
  openGrid(kind: GridTarget): void;
  /** Show a session's own tab: its chat or terminal (by its mode); its file tabs stay. Expand its project, load its transcript (which marks it read). */
  openSession(id: string): void;
  /** What a click on a tab does: a session tab opens its session, a file, diff or terminal tab shows it. */
  openTab(tab: TabRef): void;
  restoreTab(tab: TabRef): void;
  /** Takes the session's tab off its workspace (S-SH-4) and shows the tab used before it, or the home screen when none is left. Ending the session is not its job. */
  closeTab(id: string): void;
  /** `closeTab` for several sessions; with `everyTab` (a deleted session) their file, diff and terminal tabs go too. */
  closeTabs(ids: string[], everyTab?: boolean): void;
  toggleSelected(id: string): void;
  selectRange(toId: string, orderedIds: string[], positions?: { from: number; to: number }): void;
  clearSelection(): void;
  /** Open a file or a diff as a tab of its session's workspace (once) and show it over that session's chat or terminal. */
  openViewer(viewer: Viewer): void;
  /** Close the file or diff tab on screen (Ctrl W; a diff whose file is no longer changed) and show the tab used before it. Never sleeps a session. */
  closeViewer(): void;
  /** Close file, diff and terminal tabs by tab id; when the one on screen goes, the tab used before it shows. Never sleeps a session. */
  closeFileTabs(ids: string[]): void;
  /** Collapse or expand the sidebar and save the choice in `settings.sidebar.collapsed`. */
  setSidebarCollapsed(collapsed: boolean): void;
  /** Resize the open sidebar: clamped to 220-480 px, saved in the page's storage (not in the settings) and written to `--sidebar-w`. */
  setSidebarWidth(width: number, persist?: boolean): void;
  setHostFilter(hostId: string | null): void;
  /** Change the theme and save it. */
  setTheme(theme: Theme): void;
  /** Change the interface language and save it. (`i18n.setLanguage` only switches the display.) */
  setLanguage(language: Language): void;
  setPaletteOpen(open: boolean, mode?: PaletteMode): void;
  setPaletteMode(mode: PaletteMode): void;
  setDetailsOpen(open: boolean): void;
  /** Pick a tab of the Details pane; whether the pane is open stays as it is. */
  setDetailsTab(tab: DetailsTab): void;
  /** Open the Details pane on `tab` (Ctrl Shift G: Changes). */
  openDetails(tab: DetailsTab): void;
  openDialog(dialog: Dialog): void;
  closeDialog(): void;
  openCreate(prefill?: CreatePrefill): void;
  closeCreate(): void;
  openSettings(section?: SettingsSection): void;
  openSettingsTarget(target: SettingsTarget): void;
  closeSettings(): void;
  toggleProject(id: string): void;
  toggleProjectSessions(id: string): void;
  retrySidebarLoad(): void;
  toggleShowDone(id: string): void;
  reset(): void;
};

const EXPANDED_PROJECTS_KEY = "ac.sidebar.expandedProjects";
const SIDEBAR_WIDTH_KEY = "ac.sidebar.width";
/** S-SB-12. `default` is the `--sidebar-w` fallback of app/layout.css (272 px, S-SH-2). */
export const SIDEBAR_WIDTH = { min: 220, max: 480, default: 272, step: 16 } as const;
const clampSidebarWidth = (width: number) => Math.max(SIDEBAR_WIDTH.min, Math.min(SIDEBAR_WIDTH.max, Math.round(width)));

function restoreSidebarWidth(): Pick<UiData, "sidebarWidth" | "sidebarWidthLoadState"> {
  try {
    const raw = localStorage.getItem(SIDEBAR_WIDTH_KEY);
    if (raw === null) return { sidebarWidth: SIDEBAR_WIDTH.default, sidebarWidthLoadState: "ready" };
    const saved = Number(raw);
    if (raw.trim() && Number.isFinite(saved)) return { sidebarWidth: clampSidebarWidth(saved), sidebarWidthLoadState: "ready" };
  } catch {
    // Unavailable storage leaves the default width.
  }
  return { sidebarWidth: SIDEBAR_WIDTH.default, sidebarWidthLoadState: "error" };
}

function restoreExpandedProjects(): Pick<UiData, "expandedSessionProjects" | "expandedProjectsLoadState"> {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(EXPANDED_PROJECTS_KEY) ?? "[]");
    if (Array.isArray(stored) && stored.every((id): id is string => typeof id === "string")) {
      return { expandedSessionProjects: new Set(stored), expandedProjectsLoadState: "ready" };
    }
  } catch {
    // Invalid or unavailable storage leaves every list capped at startup.
  }
  return { expandedSessionProjects: new Set(), expandedProjectsLoadState: "error" };
}

const initial = (): UiData => ({
  view: "chat",
  gridTarget: null,
  currentSessionId: null,
  selectedSessions: new Set(),
  selectionAnchor: null,
  viewer: null,
  sidebarCollapsed: false,
  sidebarNarrow: false,
  sidebarPinnedOpen: false,
  sidebarReveal: null,
  ...restoreSidebarWidth(),
  hostFilter: null,
  theme: "system",
  language: "vi",
  languageSetting: "vi",
  paletteOpen: false,
  paletteMode: "all",
  detailsOpen: false,
  detailsTab: "changes",
  dialog: null,
  createDialog: { open: false },
  settingsSection: null,
  settingsTarget: null,
  settingsReturnView: "chat",
  openProjects: new Set(),
  ...restoreExpandedProjects(),
  showDoneProjects: new Set(),
});

function toggled(set: Set<string>, id: string): Set<string> {
  const next = new Set(set);
  if (!next.delete(id)) next.add(id);
  return next;
}

let pendingWidth: number | undefined;
const pendingExpanded = new Map<string, boolean>();

function writeSidebarStorage(key: string, value: string): void {
  try { localStorage.setItem(key, value); } catch { /* Keep the choice in memory. */ }
}

export const useUi = create<UiState>()((set, get) => ({
  ...initial(),
  setView: view => {
    const { view: from, currentSessionId } = get();
    set({ view });
    if (currentSessionId === null || (from === "chat") === (view === "chat")) return;
    currentApi()
      .sessionFocus(view === "chat" ? currentSessionId : null)
      .catch(e => console.error("could not tell the core which chat is on screen", e));
  },
  openGrid: kind => {
    // A new target also reapplies a ledger click while the grid is already open.
    set({ gridTarget: { kind }, hostFilter: null });
    get().setView("grid");
  },
  openSession: id => { void show(id, null); },
  openTab: tab => { void show(tab.session_id, tab.kind === "session" ? null : viewerOf(tab)); },
  restoreTab: tab => { void show(tab.session_id, tab.kind === "session" ? null : viewerOf(tab), false); },
  closeTab: id => get().closeTabs([id]),
  closeTabs: (ids, everyTab = false) => {
    if (!ids.length) return;
    const close = () => {
      const { currentSessionId, viewer } = get();
      // a deleted session (`everyTab`) loses its file, diff and terminal tabs too, the one on screen with them (M27-T02)
      const closing = new Set(ids);
      const tabs = useTabs.getState().workspaces.flatMap(w => w.tabs).filter(tab => closing.has(tab.session_id) && (everyTab || tab.kind === "session"));
      const next = useTabs.getState().close(tabs.map(tab => tab.id));
      // only the open session's own tab changes the screen: a file tab of it on screen stays (M28-T08)
      if (currentSessionId !== null && closing.has(currentSessionId) && (everyTab || viewer?.sessionId !== currentSessionId)) replace(next);
    };
    if (!everyTab && ids.some(hasPendingDraft)) void Promise.all(ids.map(id => flushDrafts(id))).then(close);
    else close();
  },
  toggleSelected: id => set(s => ({ selectedSessions: toggled(s.selectedSessions, id), selectionAnchor: id })),
  selectRange: (toId, orderedIds, positions) => set(s => {
    const to = positions?.to ?? orderedIds.indexOf(toId);
    if (to === -1) return s;
    const from = positions?.from ?? (s.selectionAnchor === null ? -1 : orderedIds.indexOf(s.selectionAnchor));
    if (from === -1) return { selectedSessions: new Set([toId]), selectionAnchor: toId };
    return { selectedSessions: new Set(orderedIds.slice(Math.min(from, to), Math.max(from, to) + 1)) };
  }),
  clearSelection: () => set(s => s.selectedSessions.size ? { selectedSessions: new Set() } : s),
  // the Details pane and the palette open a file of the open session; a tab of the strip (`openTab`) also switches session
  openViewer: viewer => {
    set({ viewer });
    useTabs.getState().open(viewer.sessionId, viewerItem(viewer));
  },
  closeViewer: () => {
    const { viewer } = get();
    if (!viewer) return;
    const tab = itemTab(viewer.sessionId, viewerItem(viewer));
    // ponytail: a tab the core has not returned yet stays; the session's own tab shows, as its Back does
    if (tab) get().closeFileTabs([tab.id]);
    else show(viewer.sessionId, null);
  },
  closeFileTabs: ids => {
    const { viewer, currentSessionId } = get();
    const open = viewer ? itemTab(viewer.sessionId, viewerItem(viewer)) : undefined;
    const next = useTabs.getState().close(ids);
    if (!open || !ids.includes(open.id)) return;
    if (viewer!.sessionId === currentSessionId) replace(next);
    else set({ viewer: null });
  },
  setSidebarCollapsed: collapsed => {
    set({ sidebarCollapsed: collapsed, sidebarPinnedOpen: !collapsed });
    // `settings.sidebar` is saved whole, so start from what is stored now: it also holds the M2 list options.
    void saveSidebarPrefs(currentApi(), { collapsed }).catch(() => undefined);
  },
  setSidebarWidth: (width, persist = true) => {
    if (!Number.isFinite(width)) return;
    const sidebarWidth = clampSidebarWidth(width);
    set({ sidebarWidth });
    if (!persist) return;
    if (get().sidebarWidthLoadState === "ready") writeSidebarStorage(SIDEBAR_WIDTH_KEY, String(sidebarWidth));
    else pendingWidth = sidebarWidth;
  },
  setHostFilter: hostFilter => set({ hostFilter }),
  setTheme: theme => {
    set({ theme });
    void savePreferences(currentApi(), { theme }).catch(() => undefined);
  },
  setLanguage: language => {
    applyLanguage(language);
    void savePreferences(currentApi(), { language }).catch(() => undefined);
  },
  setPaletteOpen: (paletteOpen, mode = "all") => {
    if (!paletteOpen || !anyOpen()) set({ paletteOpen, paletteMode: paletteOpen ? mode : "all" });
  },
  setPaletteMode: paletteMode => { if (get().paletteOpen) set({ paletteMode }); },
  setDetailsOpen: detailsOpen => set({ detailsOpen }),
  setDetailsTab: detailsTab => set({ detailsTab }),
  openDetails: detailsTab => set({ detailsOpen: true, detailsTab }),
  openDialog: dialog => set({ dialog }),
  closeDialog: () => set({ dialog: null }),
  openCreate: prefill => set({ createDialog: { open: true, ...prefill } }),
  closeCreate: () => set({ createDialog: { open: false } }),
  openSettings: section => get().openSettingsTarget({ pane: section ?? "general" }),
  openSettingsTarget: target => {
    if (target.intent === "toggle" && get().view === "settings" && get().settingsSection === target.pane) {
      get().closeSettings();
      return;
    }
    const from = get().view;
    if (from !== "settings") set({ settingsReturnView: from });
    get().setView("settings");
    set({ settingsSection: target.pane, settingsTarget: { ...target } });
  },
  closeSettings: () => {
    get().setView(get().settingsReturnView);
    set({ settingsTarget: null });
  },
  toggleProject: id => set(s => ({ openProjects: toggled(s.openProjects, id) })),
  toggleProjectSessions: id => {
    const expandedSessionProjects = toggled(get().expandedSessionProjects, id);
    set({ expandedSessionProjects });
    if (get().expandedProjectsLoadState === "ready") {
      writeSidebarStorage(EXPANDED_PROJECTS_KEY, JSON.stringify([...expandedSessionProjects]));
    } else {
      pendingExpanded.set(id, expandedSessionProjects.has(id));
    }
  },
  retrySidebarLoad: () => {
    if (get().sidebarWidthLoadState === "error") {
      const restored = restoreSidebarWidth();
      if (restored.sidebarWidthLoadState === "ready") {
        set(restored);
        if (pendingWidth !== undefined) get().setSidebarWidth(pendingWidth);
        pendingWidth = undefined;
      }
    }
    if (get().expandedProjectsLoadState === "error") {
      const restored = restoreExpandedProjects();
      if (restored.expandedProjectsLoadState === "ready") {
        const expanded = restored.expandedSessionProjects;
        for (const [id, open] of pendingExpanded) {
          if (open) expanded.add(id);
          else expanded.delete(id);
        }
        set(restored);
        if (pendingExpanded.size) writeSidebarStorage(EXPANDED_PROJECTS_KEY, JSON.stringify([...expanded]));
        pendingExpanded.clear();
      }
    }
  },
  toggleShowDone: id => set(s => ({ showDoneProjects: toggled(s.showDoneProjects, id) })),
  // Theme and language are the user's saved preferences, not session state: a test picks the
  // language in `beforeEach` (`setLanguage("en")`) and `renderWithApi` resets the stores after that.
  reset: () => {
    pendingWidth = undefined;
    pendingExpanded.clear();
    set(s => ({ ...initial(), theme: s.theme, language: s.language, languageSetting: s.languageSetting }));
  },
}));

resetters.push(() => useUi.getState().reset());

export function applyLoadedSettings(settings: Settings): void {
  applyLanguage(settings.language);
  useUi.setState({ theme: settings.theme, sidebarCollapsed: settings.sidebar.collapsed });
}

export function useLoadBeforeSaveNotice(api: Api): void {
  const t = useT();
  const language = useUi(s => s.language);
  const settingsFailed = useSettings(s => s.loadState === "error");
  const tabsFailed = useTabs(s => s.loadState === "error");
  const sidebarFailed = useUi(s => s.sidebarWidthLoadState === "error" || s.expandedProjectsLoadState === "error");
  const dbFailed = useDbWorkspace(s => s.loadState === "error");
  const [retrying, setRetrying] = useState(false);
  const key = "m33.loadBeforeSave";

  useEffect(() => () => clearFlash(key), []);

  useEffect(() => {
    if (retrying || !(settingsFailed || tabsFailed || sidebarFailed || dbFailed)) {
      clearFlash(key);
      return;
    }
    async function retry() {
      setRetrying(true);
      const reads: Promise<unknown>[] = [];
      if (settingsFailed) reads.push(useSettings.getState().load(api).then(applyLoadedSettings));
      if (tabsFailed) reads.push(useTabs.getState().load(api).then(tab => {
        const ui = useUi.getState();
        if (tab && ui.currentSessionId === null) ui.restoreTab(tab);
      }));
      if (sidebarFailed) useUi.getState().retrySidebarLoad();
      if (dbFailed) useDbWorkspace.getState().retryLoad();
      await Promise.allSettled(reads);
      setRetrying(false);
    }
    flash(t(key), { key, kind: "warning", persistent: true, action: { label: t("m33.retryLoad"), onClick: () => void retry() } });
  }, [api, t, language, settingsFailed, tabsFailed, sidebarFailed, dbFailed, retrying]);
}

let navigationRequest = 0;
/** Show a session's own tab (`viewer` null) or one of its file or diff tabs, and open that tab in its workspace. */
async function show(id: string, viewer: Viewer | null, openTab = true): Promise<void> {
  const request = ++navigationRequest;
  const { currentSessionId, view } = useUi.getState();
  const switching = id !== currentSessionId;
  if (switching && currentSessionId !== null && hasPendingDraft(currentSessionId)) {
    await flushDrafts(currentSessionId);
    if (request !== navigationRequest || useUi.getState().currentSessionId !== currentSessionId || useUi.getState().view !== view) return;
  }
  void hydrateDraft(currentApi(), id);
  const reveal = (s: Session) => ({ openProjects: new Set(useUi.getState().openProjects).add(s.project_id) });
  const known = useSessions.getState().byId[id];
  useUi.setState({ currentSessionId: id, selectionAnchor: id, view: "chat", viewer, ...(known ? reveal(known) : {}) });
  if (!known) {
    // the sessions have not arrived yet (the app has only just started): expand the sidebar's project when this one does
    const off = useSessions.subscribe(state => {
      if (useUi.getState().currentSessionId !== id) return off(); // the user went elsewhere: nothing to settle
      const found = state.byId[id];
      if (!found) return;
      off();
      useUi.setState(reveal(found));
    });
  }
  // another file of the open session needs no new read of its transcript
  if (switching || viewer === null) {
    useTranscript
      .getState()
      .fetch(currentApi(), id)
      .catch(e => flash(describeError(e)));
  }
  // S-SH-4 (M28-T07): every way to open a session ends here, so every way opens its workspace at its tab; nothing sleeps
  if (openTab) useTabs.getState().open(id, viewer ? viewerItem(viewer) : undefined);
  useNav.getState().push(id);
}
/** The tab on screen was closed: `next` shows in the chat; with none, or elsewhere (Split view, Database), no session is open. */
function replace(next: TabRef | null): void {
  const { view } = useUi.getState();
  if (view === "chat" && next !== null) {
    useUi.getState().openTab(next);
    return;
  }
  useUi.setState({ currentSessionId: null, viewer: null });
  // the home screen shows: no chat is on screen, and the core is told as `setView` tells it
  if (view === "chat") currentApi().sessionFocus(null).catch(e => console.error("could not tell the core which chat is on screen", e));
}

/** The only writer of `--sidebar-w`, which app/layout.css turns into the sidebar column; no React render per pixel of a drag. */
const applySidebarWidth = (width: number) => document.documentElement.style.setProperty("--sidebar-w", `${width}px`);
applySidebarWidth(useUi.getState().sidebarWidth);
useUi.subscribe((state, before) => {
  if (state.sidebarWidth !== before.sidebarWidth) applySidebarWidth(state.sidebarWidth);
});

useSessions.subscribe(({ byId, loaded }) => {
  if (!loaded) return;
  const { selectedSessions, selectionAnchor } = useUi.getState();
  const remaining = [...selectedSessions].filter(id => Object.hasOwn(byId, id));
  const anchor = selectionAnchor !== null && Object.hasOwn(byId, selectionAnchor) ? selectionAnchor : null;
  if (remaining.length !== selectedSessions.size || anchor !== selectionAnchor) {
    useUi.setState({ selectedSessions: new Set(remaining), selectionAnchor: anchor });
  }
});

/**
 * Auto-collapse is presentation only: it must never overwrite the saved preference. A narrow window and the database screen
 * (S-VI-13: one side panel, so the app sidebar is the rail while it is open) fold the sidebar the same way, and Ctrl+B pins it
 * open in either; leaving the screen gives back whatever the user had.
 */
export const sidebarIsCollapsed = (s: Pick<UiData, "sidebarCollapsed" | "sidebarNarrow" | "sidebarPinnedOpen" | "view">) =>
  s.sidebarCollapsed || ((s.sidebarNarrow || s.view === "db") && !s.sidebarPinnedOpen);
