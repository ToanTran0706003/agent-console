import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { DEFAULT_SIDEBAR, useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { sidebarIsCollapsed, useUi, viewerOf } from "../../state/ui";
import { Menu, type MenuItem } from "../../ui/Menu";
import { absolutePath } from "../files/tree";
import { copySessionText } from "../sidebar/SessionMenu";
import { useBulkSleep } from "../sidebar/bulkSleep";
import { requestCloseTab, requestCloseTabs } from "./closing";
import { closeTerminals } from "./CloseTerminal";

/** A tab of the open workspace's strip, by its tab id, or a session's own tab by the session's id (the keys pass that). */
const stripIndex = (id: string) => useTabs.getState().strip.findIndex(tab => tab.id === id || (tab.kind === "session" && tab.session_id === id));

export function toggleTabPin(id: string): void {
  const { strip, pin } = useTabs.getState();
  const tab = strip[stripIndex(id)];
  if (tab) pin(tab.id, !tab.pinned);
}

/** One place left or right in the strip, past file and session tabs alike, inside its group (pinned or not). */
export function moveTabBy(id: string, direction: -1 | 1): void {
  const { strip, move } = useTabs.getState();
  const index = stripIndex(id);
  if (index !== -1) move(strip[index]!.id, index + direction);
}

function revealInSidebar(id: string): void {
  const session = useSessions.getState().byId[id];
  if (!session) return;
  const ui = useUi.getState();
  const byProject = (useSettings.getState().settings?.sidebar ?? DEFAULT_SIDEBAR).group_by === "project";
  ui.openSession(id);
  ui.clearSelection();
  if (sidebarIsCollapsed(useUi.getState())) ui.setSidebarCollapsed(false);
  useUi.setState(s => ({
    sidebarReveal: id,
    hostFilter: s.hostFilter === session.host_id ? s.hostFilter : null,
    expandedSessionProjects: new Set(s.expandedSessionProjects).add(session.project_id),
    // the by-project list shows its project's done sessions; a flat list shows only this one (Sidebar keeps the revealed id)
    showDoneProjects: session.state === "done" && byProject ? new Set(s.showDoneProjects).add(session.project_id) : s.showDoneProjects,
  }));
}

/**
 * S-SH-7 (M28-T09): close tabs of every kind: a session tab goes through the Sleep flow (and stays if its sleep fails), a file
 * or diff tab just goes, and a terminal tab whose shell runs a command waits for its own question (M27-T02).
 */
function closeAll(tabs: TabRef[]): void {
  const files = tabs.filter(tab => tab.kind === "file" || tab.kind === "diff").map(tab => tab.id);
  const terminals = tabs.filter(tab => tab.kind === "terminal").map(tab => tab.id);
  const sessions = tabs.filter(tab => tab.kind === "session").map(tab => tab.session_id);
  if (files.length) useUi.getState().closeFileTabs(files);
  if (terminals.length) closeTerminals(terminals);
  if (sessions.length) requestCloseTabs(sessions);
}

/** S-SH-7: actions on the tab, independent of the sidebar's session menu. A file, diff or terminal tab (M28-T08, M27-T02) has only its own. */
export function TabMenu({ tab, anchor, onClose }: { tab: TabRef; anchor: HTMLButtonElement; onClose(): void }) {
  const t = useT();
  const id = tab.session_id;
  const session = useSessions(s => s.byId[id]);
  const strip = useTabs(s => s.strip);
  // requestCloseTabs waits for a bulk Sleep that is already running or asking
  const bulkBusy = useBulkSleep(s => s.busy || s.question !== null);
  const at = strip.findIndex(other => other.id === tab.id);
  if (!session || at < 0) return null;
  const isPinned = strip[at]!.pinned;
  const arrange: MenuItem[] = [
    { kind: "item", label: t(isPinned ? "tabs.unpin" : "tabs.pin"), icon: "pin", onSelect: () => toggleTabPin(tab.id) },
    { kind: "item", label: t("tabs.moveLeft"), icon: "chevl", disabled: at === 0 || strip[at - 1]!.pinned !== isPinned, onSelect: () => moveTabBy(tab.id, -1) },
    { kind: "item", label: t("tabs.moveRight"), icon: "chevr", disabled: at === strip.length - 1 || strip[at + 1]!.pinned !== isPinned, onSelect: () => moveTabBy(tab.id, 1) },
  ];
  if (tab.kind !== "session") {
    // closing a file, diff or terminal tab only removes it (a terminal's shell ends, after its question when it runs a command):
    // no session sleeps, so the session-only items are not here. A terminal's path is its session's folder, where its shell
    // runs (M27-T02).
    const viewer = viewerOf(tab);
    const path = viewer.kind === "terminal" ? null : viewer.path;
    const items: MenuItem[] = [
      { kind: "item", label: t("palette.closeTab"), icon: "x", disabled: isPinned, onSelect: () => (tab.kind === "terminal" ? closeTerminals([tab.id]) : useUi.getState().closeFileTabs([tab.id])) },
      { kind: "sep" },
      ...arrange,
      { kind: "sep" },
      { kind: "item", label: t("session.copyPath"), icon: "copy", onSelect: () => copySessionText(path === null ? session.cwd : absolutePath(session.cwd, path)) },
    ];
    const title = path === null ? t("tab.terminal", { n: tab.target ?? "" }) : path.slice(path.lastIndexOf("/") + 1);
    return <Menu label={t("tabs.menu", { title })} anchor={anchor} items={items} onClose={onClose} />;
  }
  // M28-T09: the bulk closes take the workspace's file and diff tabs too
  const all = strip.filter(other => !other.pinned);
  const others = all.filter(other => other.id !== tab.id);
  const right = strip.slice(at + 1).filter(other => !other.pinned);
  const items: MenuItem[] = [
    { kind: "item", label: t("palette.closeTab"), icon: "x", disabled: isPinned, onSelect: () => requestCloseTab(id) },
    { kind: "item", label: t("tabs.closeOthers"), disabled: bulkBusy || !others.length, onSelect: () => closeAll(others) },
    { kind: "item", label: t("tabs.closeRight"), disabled: bulkBusy || !right.length, onSelect: () => closeAll(right) },
    { kind: "item", label: t("tabs.closeAll"), disabled: bulkBusy || !all.length, onSelect: () => closeAll(all) },
    { kind: "sep" },
    ...arrange,
    { kind: "sep" },
    { kind: "item", label: t("tabs.revealInSidebar"), icon: "sidebar", onSelect: () => revealInSidebar(id) },
    { kind: "item", label: t("session.copyPath"), icon: "copy", onSelect: () => copySessionText(session.cwd) },
  ];
  return <Menu label={t("tabs.menu", { title: session.title })} anchor={anchor} items={items} onClose={onClose} />;
}
