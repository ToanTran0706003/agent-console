import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { create } from "zustand";
import { showTab } from "../../app/sessionKeys";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { tabPath } from "../../state/ui";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { statusVisual } from "../sidebar/status";
import { DiffLetter } from "./FileTab";

/** The open list: the workspace's tabs by recent use, as they were when it opened, and the chosen one. */
const useSwitcher = create<{ open: { tabs: TabRef[]; index: number } | null }>()(() => ({ open: null }));
resetters.push(() => useSwitcher.setState({ open: null }));

/**
 * Ctrl Tab (1) and Ctrl Shift Tab (-1), S-SH-4 (M28-T09): the first press opens the list one step from the tab on screen (`at`,
 * -1 for none), each next press steps, wrapping. A workspace of fewer than two tabs has nothing to switch to.
 */
export function stepSwitcher(direction: 1 | -1, tabs: TabRef[], at: number): void {
  const open = useSwitcher.getState().open;
  const list = open?.tabs ?? tabs;
  if (list.length < 2) return;
  const from = open ? open.index : at;
  const index = from < 0 ? (direction === 1 ? 0 : list.length - 1) : (from + direction + list.length) % list.length;
  useSwitcher.setState({ open: { tabs: list, index } });
}

/** One row: the tab's glyph (a session's state, else the file, diff or terminal glyph), its title, and a diff's status letter (M28-T10). */
function Row({ tab, selected }: { tab: TabRef; selected: boolean }) {
  const t = useT();
  const session = useSessions(s => s.byId[tab.session_id]);
  const path = tabPath(tab);
  const row = useRef<HTMLDivElement>(null);
  // a long list keeps the chosen row in view
  useEffect(() => { if (selected) row.current?.scrollIntoView?.({ block: "nearest" }); }, [selected]);
  return <div ref={row} role="option" aria-selected={selected} className="tab-switcher-row">
    {tab.kind !== "session" ? <Icon name={tab.kind === "diff" ? "diff" : tab.kind === "terminal" ? "terminal" : "file"} size={14} /> : session ? <StateGlyph visual={statusVisual(session)} /> : null}
    <span className="tab-switcher-title">{tab.kind === "session" ? session?.title : tab.kind === "terminal" ? t("tab.terminal", { n: tab.target ?? "" }) : path.slice(path.lastIndexOf("/") + 1)}</span>
    {tab.kind === "diff" && <DiffLetter tab={tab} />}
  </div>;
}

/**
 * The list Ctrl Tab shows while Ctrl is held (S-SH-4, M28-T09): releasing Ctrl (every Ctrl, Alt and Meta, for a rebound chord)
 * opens the chosen tab; Esc and leaving the window close it and change nothing. The focus stays where it was.
 */
export function TabSwitcher() {
  const t = useT();
  const open = useSwitcher(s => s.open);
  const shown = open !== null;
  useEffect(() => {
    if (!shown) return;
    const cancel = () => useSwitcher.setState({ open: null });
    const keyup = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const chosen = useSwitcher.getState().open;
      cancel();
      const tab = chosen?.tabs[chosen.index];
      if (tab && Object.hasOwn(useSessions.getState().byId, tab.session_id)) showTab(tab);
    };
    const keydown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || composing(event)) return; // an IME keeps its own Esc (S-GL-10)
      event.preventDefault();
      event.stopImmediatePropagation();
      cancel();
    };
    window.addEventListener("keyup", keyup, true);
    window.addEventListener("keydown", keydown, true);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keyup", keyup, true);
      window.removeEventListener("keydown", keydown, true);
      window.removeEventListener("blur", cancel);
    };
  }, [shown]);
  if (!open) return null;
  return createPortal(<div className="tab-switcher" role="listbox" aria-label={t("tabs.switcher")}>
    <div className="tab-switcher-heading section-label" aria-hidden="true">{t("tabs.switcher")}</div>
    {open.tabs.map((tab, index) => <Row key={tab.id} tab={tab} selected={index === open.index} />)}
  </div>, document.body);
}
