import { memo, useId, type KeyboardEvent, type MouseEvent } from "react";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { Tooltip } from "../../ui/Tooltip";
import { stateKey, statusVisual } from "../sidebar/status";

/**
 * The pointer and keys of a tab of the strip: a click opens it; the × (a span), a middle-click and Delete close it unless it is
 * pinned; the Menu key, Shift F10 and a right-click open its menu.
 */
export function tabEvents(pinned: boolean, open: () => void, close: () => void, menu: (anchor: HTMLButtonElement) => void) {
  return {
    onClick: (event: MouseEvent<HTMLButtonElement>) => {
      if (event.target instanceof Element && event.target.closest(".session-tab-close")) close();
      else open();
    },
    onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => {
      if (composing(event) || event.ctrlKey || event.altKey || event.metaKey) return;
      if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
        event.preventDefault();
        menu(event.currentTarget);
        return;
      }
      if (pinned || event.key !== "Delete" || event.shiftKey) return;
      event.preventDefault();
      close();
    },
    onContextMenu: (event: MouseEvent<HTMLButtonElement>) => { event.preventDefault(); menu(event.currentTarget); },
    // a middle press must not start the browser's autoscroll; its release closes the tab
    onMouseDown: (event: MouseEvent<HTMLButtonElement>) => { if (event.button === 1) event.preventDefault(); },
    onAuxClick: (event: MouseEvent<HTMLButtonElement>) => { if (event.button === 1) { event.preventDefault(); if (!pinned) close(); } },
  };
}

/**
 * One tab of the title bar: a session you opened (S-SH-4). It selects only primitives of its session, so a streaming session
 * (its transcript, its usage, its time) never draws the strip again (CEO N1). The × is a span for the pointer: the tab is the one
 * control, and Delete closes it from the keyboard. As in the reference app (M28-T11): one agent icon; before it the state glyph only
 * while the session works, waits on a permission or failed, or a bell while it has an unseen finished turn (a live state wins).
 */
export const SessionTab = memo(function SessionTab({ id, tabId, selected, tabbable, onOpen, onClose, onMenu }: {
  id: string;
  /** The tab's own id (the menu and the drag use it). */
  tabId: string;
  selected: boolean;
  tabbable: boolean;
  onOpen(id: string): void;
  onClose(id: string): void;
  /** Called with the tab's id. */
  onMenu(tabId: string, anchor: HTMLButtonElement): void;
}) {
  const t = useT();
  const describedBy = useId();
  const title = useSessions(s => s.byId[id]?.title);
  const agent = useSessions(s => s.byId[id]?.agent);
  const visual = useSessions(s => { const session = s.byId[id]; return session ? statusVisual(session) : undefined; });
  const state = useSessions(s => s.byId[id]?.state);
  const unread = useSessions(s => s.byId[id]?.unread === true);
  const pinned = useTabs(s => s.pinned.has(id));
  if (title === undefined || agent === undefined || visual === undefined || state === undefined) return null;
  const name = `${title} · ${t(`agent.${agent}`)}`;
  const bell = unread && state !== "working" && state !== "needs_permission";
  const glyph = !bell && (visual === "work" || visual === "attention" || visual === "fail");

  return <Tooltip content={name}>
    <button type="button" role="tab" className={`session-tab${selected ? " selected" : ""}${bell ? " unread" : ""}${pinned ? " pinned" : ""}`}
      aria-selected={selected} tabIndex={tabbable ? 0 : -1} aria-label={name} aria-describedby={describedBy}
      aria-haspopup="menu" data-tab-id={tabId} data-tab-session={id} data-agent={agent}
      {...tabEvents(pinned, () => onOpen(id), () => onClose(id), anchor => onMenu(tabId, anchor))}>
      {bell && <span className="tab-bell" aria-hidden="true"><Icon name="bell" size={12} /></span>}
      {glyph && <StateGlyph visual={visual} />}
      <Icon name={agent === "blank" ? "terminal" : agent} size={12} />
      <span className="session-tab-title">{title}</span>
      {!pinned && <span className="session-tab-close" aria-hidden="true"><Icon name="x" size={12} /></span>}
      <span id={describedBy} hidden>{bell ? `${t("sidebar.unread")} ${t(stateKey(state))}` : t(stateKey(state))}</span>
    </button>
  </Tooltip>;
});
