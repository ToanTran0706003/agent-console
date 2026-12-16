import { useEffect, useState } from "react";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useAccounts } from "../../state/accounts";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { useSetupProgress } from "./setupGuide";
import "../../next/settings/panes/setup-guide/setup-guide.css";

export function SetupProgressRing({ done, total }: { done: number; total: number }) {
  return <svg className="setup-progress-ring" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <circle className="setup-progress-track" cx="8" cy="8" r="6" strokeWidth="2" />
    <circle className="setup-progress-value" cx="8" cy="8" r="6" strokeWidth="2" pathLength="1" strokeDasharray={`${done / total} 1`} transform="rotate(-90 8 8)" />
  </svg>;
}

// ponytail: move this per-machine preference to settings when Rust adds a field.
const DISMISSED = "ac.setupGuide.dismissed";
export function SetupGuideSidebarEntry() {
  const t = useT(), progress = useSetupProgress();
  const api = useApi();
  const collapsed = useUi(sidebarIsCollapsed);
  const [dismissed, setDismissed] = useState(() => {
    try { return localStorage.getItem(DISMISSED) === "true"; } catch { return false; }
  });
  useEffect(() => {
    if (dismissed) return;
    const store = useAccounts.getState();
    void store.load().then(() => store.checkAccounts()).catch(() => { /* Unknown logins remain incomplete. */ });
  }, [api, dismissed]);
  if (dismissed || progress.done === progress.total) return null;
  const label = t("sg.sidebar", { done: progress.done, total: progress.total });
  // the same row as Cài đặt below it; only the icon rail hides the label, so only the rail gets a tooltip (UI_AUDIT_2 A4)
  const open = <button className={`nv${collapsed ? " btn btn-ghost btn-icon" : ""}`} type="button" aria-label={label} onClick={() => useUi.getState().openSettings("setup-guide")}>
    <SetupProgressRing {...progress} />{collapsed ? null : <span className="nl">{label}</span>}
  </button>;
  return <div className={`setup-guide-entry${collapsed ? " setup-guide-entry-collapsed" : ""}`}>
    {collapsed ? <Tooltip content={label} side="right">{open}</Tooltip> : open}
    {!collapsed && <Tooltip content={t("sg.hideTooltip")}><button className="btn btn-ghost btn-icon-xs" type="button" aria-label={t("sg.hide")} onClick={() => {
      setDismissed(true);
      try { localStorage.setItem(DISMISSED, "true"); } catch { /* Dismiss for this run if machine storage is unavailable. */ }
    }}><Icon name="x" size={12} /></button></Tooltip>}
  </div>;
}

export function SetupGuideNavEntry({ active, onSelect }: { active: boolean; onSelect: () => void }) {
  const t = useT(), progress = useSetupProgress();
  // the same row as every other pane in the nav; the ring stands where their icon does
  return <button type="button" className="settings-nav-item" aria-label={t("sg.title")} aria-current={active ? "page" : undefined} onClick={onSelect}>
    <SetupProgressRing {...progress} /><span>{t("sg.title")}</span>
  </button>;
}
