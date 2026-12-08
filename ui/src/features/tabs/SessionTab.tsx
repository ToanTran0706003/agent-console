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
 * One tab of the title bar: a session you opened (S-SH-4). It selects only primitives of its session, so a streaming session
 * (its transcript, its usage, its time) never draws the strip again (CEO N1). The × is a span for the pointer: the tab is the one
 * control, and Delete closes it from the keyboard.
 */
export const SessionTab = memo(function SessionTab({ id, selected, tabbable, onOpen, onClose, onMenu }: {
  id: string;
  selected: boolean;
  tabbable: boolean;
  onOpen(id: string): void;
  onClose(id: string): void;
  onMenu(id: string, anchor: HTMLButtonElement): void;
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
  // Below 140 px the strip drops the agent icon (tabs.css), so the name and the tooltip say which agent runs the session
  const name = `${title} · ${t(`agent.${agent}`)}`;

  const click = (event: MouseEvent<HTMLButtonElement>) => {
    if (event.target instanceof Element && event.target.closest(".session-tab-close")) onClose(id);
    else onOpen(id);
  };
  const keys = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (composing(event) || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
      event.preventDefault();
      onMenu(id, event.currentTarget);
      return;
    }
    if (pinned || event.key !== "Delete" || event.shiftKey) return;
    event.preventDefault();
    onClose(id);
  };
  return <Tooltip content={name}>
    <button type="button" role="tab" className={`session-tab${selected ? " selected" : ""}${unread ? " unread" : ""}${pinned ? " pinned" : ""}`}
      aria-selected={selected} tabIndex={tabbable ? 0 : -1} aria-label={name} aria-describedby={describedBy}
      aria-haspopup="menu"
      data-tab-session={id} data-agent={agent} onClick={click} onKeyDown={keys}
      onContextMenu={event => { event.preventDefault(); onMenu(id, event.currentTarget); }}
      // a middle press must not start the browser's autoscroll; its release closes the tab
      onMouseDown={event => { if (event.button === 1) event.preventDefault(); }}
      onAuxClick={event => { if (event.button === 1) { event.preventDefault(); if (!pinned) onClose(id); } }}>
      <StateGlyph visual={visual} />
      <Icon name={agent === "blank" ? "terminal" : agent} size={14} />
      {!pinned && <>
        <span className="session-tab-title">{title}</span>
        <span className="session-tab-close" aria-hidden="true"><Icon name="x" size={12} /></span>
      </>}
      <span id={describedBy} hidden>{t(stateKey(state))}</span>
    </button>
  </Tooltip>;
});
