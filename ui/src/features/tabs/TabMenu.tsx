import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { DEFAULT_SIDEBAR, useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Menu, type MenuItem } from "../../ui/Menu";
import { copySessionText } from "../sidebar/SessionMenu";
import { useBulkSleep } from "../sidebar/bulkSleep";
import { requestCloseTab, requestCloseTabs } from "./closing";

export function toggleTabPin(id: string): void {
  const { tabs, pinned, pin, save } = useTabs.getState();
  if (!tabs.includes(id)) return;
  pin(id, !pinned.has(id));
  save(useUi.getState().currentSessionId);
}

export function moveTabBy(id: string, direction: -1 | 1): void {
  const { tabs, move, save } = useTabs.getState();
  move(id, tabs.indexOf(id) + direction);
  if (useTabs.getState().tabs !== tabs) save(useUi.getState().currentSessionId);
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

/** S-SH-7: actions on the tab, independent of the sidebar's session menu. */
export function TabMenu({ id, anchor, onClose }: { id: string; anchor: HTMLButtonElement; onClose(): void }) {
  const t = useT();
  const session = useSessions(s => s.byId[id]);
  const tabs = useTabs(s => s.tabs);
  const pinned = useTabs(s => s.pinned);
  // requestCloseTabs waits for a bulk Sleep that is already running or asking
  const bulkBusy = useBulkSleep(s => s.busy || s.question !== null);
  const index = tabs.indexOf(id);
  if (!session || index < 0) return null;
  const isPinned = pinned.has(id);
  const all = tabs.filter(other => !pinned.has(other));
  const others = all.filter(other => other !== id);
  const right = tabs.slice(index + 1).filter(other => !pinned.has(other));
  const items: MenuItem[] = [
    { kind: "item", label: t("palette.closeTab"), icon: "x", disabled: isPinned, onSelect: () => requestCloseTab(id) },
    { kind: "item", label: t("tabs.closeOthers"), disabled: bulkBusy || !others.length, onSelect: () => requestCloseTabs(others) },
    { kind: "item", label: t("tabs.closeRight"), disabled: bulkBusy || !right.length, onSelect: () => requestCloseTabs(right) },
    { kind: "item", label: t("tabs.closeAll"), disabled: bulkBusy || !all.length, onSelect: () => requestCloseTabs(all) },
    { kind: "sep" },
    { kind: "item", label: t(isPinned ? "tabs.unpin" : "tabs.pin"), icon: "pin", onSelect: () => toggleTabPin(id) },
    { kind: "item", label: t("tabs.moveLeft"), icon: "chevl", disabled: index === 0 || pinned.has(tabs[index - 1]!) !== isPinned, onSelect: () => moveTabBy(id, -1) },
    { kind: "item", label: t("tabs.moveRight"), icon: "chevr", disabled: index === tabs.length - 1 || pinned.has(tabs[index + 1]!) !== isPinned, onSelect: () => moveTabBy(id, 1) },
    { kind: "sep" },
    { kind: "item", label: t("tabs.revealInSidebar"), icon: "sidebar", onSelect: () => revealInSidebar(id) },
    { kind: "item", label: t("session.copyPath"), icon: "copy", onSelect: () => copySessionText(session.cwd) },
  ];
  return <Menu label={t("tabs.menu", { title: session.title })} anchor={anchor} items={items} onClose={onClose} />;
}
