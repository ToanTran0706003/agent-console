import { showSession } from "../../app/sessionKeys";
import { openNewTab } from "../../app/newSession";
import { useSessions } from "../../state/sessions";
import { itemTab, useTabs } from "../../state/tabs";
import { useUi, viewerItem } from "../../state/ui";
import { useHotkey } from "../../ui/hotkeys";
import { requestCloseTab } from "./closing";
import { moveTabBy, toggleTabPin } from "./TabMenu";

// S-GL-4, S-SH-4 (M20-T27): the keys of the session tabs. They read the stores when pressed, so they never draw anything.

/** The tabs the strip draws: those whose session exists, in strip order. */
function shown(): string[] {
  const { byId } = useSessions.getState();
  return useTabs.getState().tabs.filter(id => Object.hasOwn(byId, id));
}

/** The selected tab: the open session, while the chat shows it. */
function selected(): string | null {
  const { view, currentSessionId } = useUi.getState();
  return view === "chat" ? currentSessionId : null;
}

/** The tab on screen for its keys: a file or diff tab's id, else the open session's id (its own tab); none off the chat. */
function onScreen(): string | null {
  const { view, viewer, currentSessionId } = useUi.getState();
  if (view !== "chat") return null;
  return viewer ? itemTab(viewer.sessionId, viewerItem(viewer))?.id ?? null : currentSessionId;
}

/** Ctrl W (M28-T08): the file or diff tab on screen closes, unless it is pinned. It never closes a session tab. */
function closeFileTab() {
  const { view, viewer } = useUi.getState();
  if (view === "chat" && viewer && !itemTab(viewer.sessionId, viewerItem(viewer))?.pinned) useUi.getState().closeViewer();
}

/** Ctrl Shift ] and [: the next and the previous tab in strip order, wrapping. With no tab selected: the first, or the last. */
function cycle(direction: -1 | 1) {
  const ids = shown();
  if (!ids.length) return;
  const index = ids.indexOf(selected() ?? "");
  showSession(ids[index < 0 ? (direction === 1 ? 0 : ids.length - 1) : (index + direction + ids.length) % ids.length]!);
}

/** Ctrl Tab: the tab used before this one. Ctrl Shift Tab: the one used longest ago. */
function recent(oldest: boolean) {
  const known = new Set(shown());
  const list = useTabs.getState().recent.filter(id => known.has(id));
  const here = selected();
  const target = oldest ? list.at(-1) : list[0] === here ? list[1] : list[0];
  if (target !== undefined && target !== here) showSession(target);
}

/**
 * The bracket chords switch tabs everywhere. Ctrl Tab and Ctrl Shift Tab go by use, outside a terminal only: inside one they
 * stay the way out of it (S-GL-6). "Đóng tab" has no default chord (Ctrl W is the shell's delete-word) and can be bound in
 * Settings. Ctrl W closes a file or diff tab outside a terminal, and only while one is on screen. All of them are rows of
 * Settings › Phím tắt.
 */
export function useTabKeys(ready: boolean, inSettings: boolean) {
  const options = { enabled: ready && !inSettings, allowInInput: true };
  const viewing = useUi(s => s.view === "chat" && s.viewer !== null);
  useHotkey("ctrl+shift+]", () => cycle(1), options);
  useHotkey("ctrl+shift+[", () => cycle(-1), options);
  useHotkey("ctrl+tab", () => recent(false), { ...options, outsideTerminal: true });
  useHotkey("ctrl+shift+tab", () => recent(true), { ...options, outsideTerminal: true });
  useHotkey("", () => {
    if (useUi.getState().viewer) closeFileTab();
    else {
      const id = selected();
      if (id !== null) requestCloseTab(id);
    }
  }, { ...options, actionId: "close-tab" });
  useHotkey("ctrl+w", closeFileTab, { ...options, enabled: options.enabled && viewing, outsideTerminal: true, actionId: "close-file-tab" });
  useHotkey("", () => {
    const id = onScreen();
    if (id !== null) toggleTabPin(id);
  }, { ...options, actionId: "pin-tab" });
  useHotkey("", () => {
    const id = onScreen();
    if (id !== null) moveTabBy(id, -1);
  }, { ...options, actionId: "move-tab-left" });
  useHotkey("", () => {
    const id = onScreen();
    if (id !== null) moveTabBy(id, 1);
  }, { ...options, actionId: "move-tab-right" });
  useHotkey("", openNewTab, { ...options, actionId: "new-tab" });
}
