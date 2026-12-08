import { memo } from "react";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { viewerOf } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { tabEvents } from "./SessionTab";

/**
 * A file or a diff open in the workspace (S-SH-4, M28-T08): the file or diff glyph, the file's name, its path in the tooltip,
 * and never an agent state. A click shows it; ×, a middle-click, Delete and its menu close it, and no session sleeps.
 */
export const FileTab = memo(function FileTab({ tab, selected, tabbable, onOpen, onClose, onMenu }: {
  tab: TabRef;
  selected: boolean;
  tabbable: boolean;
  onOpen(tab: TabRef): void;
  onClose(tab: TabRef): void;
  onMenu(tabId: string, anchor: HTMLButtonElement): void;
}) {
  const t = useT();
  const { path } = viewerOf(tab);
  return <Tooltip content={path}>
    <button type="button" role="tab" className={`session-tab file-tab${selected ? " selected" : ""}${tab.pinned ? " pinned" : ""}`}
      aria-selected={selected} tabIndex={tabbable ? 0 : -1} aria-label={t(tab.kind === "diff" ? "changes.diffOf" : "tabs.file", { path })}
      aria-haspopup="menu" data-tab-id={tab.id} data-tab-kind={tab.kind}
      {...tabEvents(tab.pinned, () => onOpen(tab), () => onClose(tab), anchor => onMenu(tab.id, anchor))}>
      <Icon name={tab.kind === "diff" ? "diff" : "file"} size={14} />
      {!tab.pinned && <>
        <span className="session-tab-title">{path.slice(path.lastIndexOf("/") + 1)}</span>
        <span className="session-tab-close" aria-hidden="true"><Icon name="x" size={12} /></span>
      </>}
    </button>
  </Tooltip>;
});
