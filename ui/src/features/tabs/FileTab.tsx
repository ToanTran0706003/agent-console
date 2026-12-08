import { memo } from "react";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { viewerOf } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { statusLetter } from "../changes/diff";
import { LETTERS } from "../changes/FileList";
import { useSessionChanges } from "../changes/useSessionChanges";
import { tabEvents } from "./SessionTab";

/**
 * A diff tab's status letter (`M`, `A`, `D`, `?`…) in its status colour, after its name (S-SH-4, M28-T10): what tells it from the
 * file's own tab in the strip, the Ctrl Tab list and the palette. While shown it keeps the session's status fresh, as the diff does.
 * Its 16 px slot is there before that status is known (and once the file is no longer changed) but empty, so the letter coming in
 * never widens the tab after the strip has scrolled it into view.
 */
export function DiffLetter({ tab }: { tab: TabRef }) {
  const t = useT();
  const viewer = viewerOf(tab);
  const { status } = useSessionChanges(tab.session_id);
  const letter = viewer.kind === "diff" ? statusLetter(viewer, status) : null;
  if (!letter) return <span className="chg-st tab-letter" aria-hidden="true" />;
  const { look, word } = LETTERS[letter] ?? LETTERS.M!;
  return <span className={`chg-st tab-letter ${look}`} role="img" aria-label={t(word)}><span aria-hidden="true">{letter}</span></span>;
}

/**
 * A file or a diff open in the workspace (S-SH-4, M28-T08): the file or diff glyph, the file's name, a diff's status letter (M28-T10),
 * "Tệp · <path>" or "Thay đổi · <path>" in the tooltip, and never an agent state. A click shows it; ×, a middle-click, Delete and its
 * menu close it, and no session sleeps.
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
  const diff = tab.kind === "diff";
  return <Tooltip content={`${t(diff ? "tabs.kind.diff" : "tabs.kind.file")} · ${path}`}>
    <button type="button" role="tab" className={`session-tab file-tab${selected ? " selected" : ""}${tab.pinned ? " pinned" : ""}`}
      aria-selected={selected} tabIndex={tabbable ? 0 : -1} aria-label={t(diff ? "changes.diffOf" : "tabs.file", { path })}
      aria-haspopup="menu" data-tab-id={tab.id} data-tab-kind={tab.kind}
      {...tabEvents(tab.pinned, () => onOpen(tab), () => onClose(tab), anchor => onMenu(tab.id, anchor))}>
      <Icon name={diff ? "diff" : "file"} size={14} />
      {!tab.pinned && <span className="session-tab-title">{path.slice(path.lastIndexOf("/") + 1)}</span>}
      {diff && <DiffLetter tab={tab} />}
      {!tab.pinned && <span className="session-tab-close" aria-hidden="true"><Icon name="x" size={12} /></span>}
    </button>
  </Tooltip>;
});
