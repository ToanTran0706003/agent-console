import { memo } from "react";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { tabEvents } from "./SessionTab";

/**
 * A terminal of the workspace (S-SH-4, M27-T02): the terminal glyph and "Terminal n", never an agent state. A click shows its
 * shell; ×, a middle-click, Delete and its menu close it at once, its shell ends, and no session sleeps. One of a session on another
 * host (WSL, M27-T08b) looks the same, as the reference app has no distro badge; its tooltip adds the host's name.
 */
export const TerminalTab = memo(function TerminalTab({ tab, selected, tabbable, onOpen, onClose, onMenu }: {
  tab: TabRef;
  selected: boolean;
  tabbable: boolean;
  onOpen(tab: TabRef): void;
  onClose(tab: TabRef): void;
  onMenu(tabId: string, anchor: HTMLButtonElement): void;
}) {
  const t = useT();
  const name = t("tab.terminal", { n: tab.target ?? "" });
  const hostId = useSessions(s => s.byId[tab.session_id]?.host_id);
  const host = useHosts(x => (hostId === undefined || hostId === "local" ? undefined : x.hosts.find(h => h.id === hostId)?.name ?? hostId));
  return <Tooltip content={host === undefined ? name : t("wsl27.tabTooltip", { name, host })}>
    <button type="button" role="tab" className={`session-tab file-tab${selected ? " selected" : ""}${tab.pinned ? " pinned" : ""}`}
      aria-selected={selected} tabIndex={tabbable ? 0 : -1} aria-label={name}
      aria-haspopup="menu" data-tab-id={tab.id} data-tab-kind={tab.kind}
      {...tabEvents(tab.pinned, () => onOpen(tab), () => onClose(tab), anchor => onMenu(tab.id, anchor))}>
      <Icon name="terminal" size={12} />
      <span className="session-tab-title">{name}</span>
      {!tab.pinned && <span className="session-tab-close" aria-hidden="true"><Icon name="x" size={12} /></span>}
    </button>
  </Tooltip>;
});
