import { useEffect } from "react";
import { showTab } from "../../app/sessionKeys";
import { openNewTab } from "../../app/newSession";
import type { TabRef } from "../../bindings/TabRef";
import { useApi } from "../../ipc/context";
import { useSessions } from "../../state/sessions";
import { itemTab, tabById, useTabs } from "../../state/tabs";
import { shownTabKey, tabKey, useUi, viewerItem } from "../../state/ui";
import { useHotkey } from "../../ui/hotkeys";
import { requestCloseTab } from "./closing";
import { closeTerminals } from "./CloseTerminal";
import { moveTabBy, toggleTabPin } from "./TabMenu";
import { stepSwitcher } from "./TabSwitcher";
import { newTerminal, shellEnded } from "./terminalShells";

// S-GL-4, S-SH-4 (M20-T27, M28-T09): the keys of the open workspace's tabs, of every kind. They read the stores when pressed,
// so they never draw anything.

/** The tabs the strip draws: those whose session exists, in strip order. */
function shown(): TabRef[] {
  const { byId } = useSessions.getState();
  return useTabs.getState().strip.filter(tab => Object.hasOwn(byId, tab.session_id));
}

/** The index in `tabs` of the tab on screen; -1 off the chat or when it is not one of them. */
function onScreenIn(tabs: TabRef[]): number {
  const key = shownTabKey(useUi.getState());
  return tabs.findIndex(tab => tabKey(tab) === key);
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

/**
 * Ctrl W (M28-T08): the file, diff or terminal tab on screen closes, unless it is pinned; a terminal tab through its question when
 * its shell runs a command (M27-T02). It never closes a session tab.
 */
function closeFileTab() {
  const { view, viewer } = useUi.getState();
  if (view !== "chat" || !viewer) return;
  if (viewer.kind !== "terminal") {
    if (!itemTab(viewer.sessionId, viewerItem(viewer))?.pinned) useUi.getState().closeViewer();
  } else if (tabById(viewer.tabId)?.pinned === false) closeTerminals([viewer.tabId]);
}

/** Ctrl Shift ] and [: the next and the previous tab in strip order, wrapping. With no tab on screen: the first, or the last. */
function cycle(direction: -1 | 1) {
  const tabs = shown();
  if (!tabs.length) return;
  const index = onScreenIn(tabs);
  showTab(tabs[index < 0 ? (direction === 1 ? 0 : tabs.length - 1) : (index + direction + tabs.length) % tabs.length]!);
}

/** Alt 1–9 (M28-T09): tab n of the open workspace. */
function pick(index: number) {
  const tab = shown()[index];
  if (tab) showTab(tab);
}

/** Ctrl Tab and Ctrl Shift Tab: the list of the workspace's tabs by recent use (the ones not used in this run follow in strip order). */
function recent(direction: 1 | -1) {
  const tabs = shown();
  const open = useTabs.getState().workspaces.find(w => w.key === useTabs.getState().current);
  const used = (open?.recent ?? []).flatMap(id => tabs.filter(tab => tab.id === id));
  const list = [...used, ...tabs.filter(tab => !used.includes(tab))];
  stepSwitcher(direction, list, onScreenIn(list));
}

/**
 * Ctrl Shift T (M28-T09): the open workspace's last closed tab, skipping one whose session is gone. Nothing wakes. A terminal tab
 * (M27-T02) comes back as a new one of its workspace, with a fresh shell.
 */
function reopen() {
  const { byId } = useSessions.getState();
  for (let tab = useTabs.getState().reopen(); tab; tab = useTabs.getState().reopen()) {
    if (!Object.hasOwn(byId, tab.session_id)) continue;
    if (tab.kind === "terminal") return newTerminal(tab.session_id, tab.shell);
    return showTab(tab);
  }
}

/**
 * Ctrl T (M27-T02, the reference app's Mod+T), and the "+" menu's New terminal (M27-T03): a new terminal tab in the open workspace,
 * for the session of its active tab.
 */
export function newTerminalHere() {
  const { workspaces, current } = useTabs.getState();
  const open = workspaces.find(w => w.key === current);
  const active = open?.tabs.find(tab => tab.id === open.active) ?? open?.tabs[0];
  if (active) newTerminal(active.session_id);
}

/**
 * The bracket chords and Alt 1–9 switch tabs everywhere. Ctrl Tab and Ctrl Shift Tab open the list by use, outside a terminal
 * only: inside one they stay the way out of it (S-GL-6). "Đóng tab" has no default chord (Ctrl W is the shell's delete-word) and
 * can be bound in Settings. Ctrl W closes a file or diff tab outside a terminal, and only while one is on screen; it closes the
 * terminal tab on screen from inside its terminal too, as the reference app's Mod+W does (M27-T02). Ctrl Shift T
 * reopens a closed tab. Ctrl T opens a terminal tab (M27-T02), in a terminal too while the key policy lets the app go first. All of
 * them are rows of Settings › Phím tắt. The end of a terminal tab's shell is handled here too, whatever the screen.
 */
export function useTabKeys(ready: boolean, inSettings: boolean) {
  const api = useApi();
  useEffect(() => api.on("term-ended", shellEnded), [api]);
  const options = { enabled: ready && !inSettings, allowInInput: true };
  const viewing = useUi(s => (s.view === "chat" && s.viewer !== null ? s.viewer.kind : null));
  useHotkey("ctrl+shift+]", () => cycle(1), options);
  useHotkey("ctrl+shift+[", () => cycle(-1), options);
  useHotkey("ctrl+tab", () => recent(1), { ...options, outsideTerminal: true });
  useHotkey("ctrl+shift+tab", () => recent(-1), { ...options, outsideTerminal: true });
  useHotkey("alt+1", () => pick(0), options);
  useHotkey("alt+2", () => pick(1), options);
  useHotkey("alt+3", () => pick(2), options);
  useHotkey("alt+4", () => pick(3), options);
  useHotkey("alt+5", () => pick(4), options);
  useHotkey("alt+6", () => pick(5), options);
  useHotkey("alt+7", () => pick(6), options);
  useHotkey("alt+8", () => pick(7), options);
  useHotkey("alt+9", () => pick(8), options);
  useHotkey("ctrl+shift+t", reopen, options);
  useHotkey("", () => {
    if (useUi.getState().viewer) closeFileTab();
    else {
      const id = selected();
      if (id !== null) requestCloseTab(id);
    }
  }, { ...options, actionId: "close-tab" });
  useHotkey("ctrl+w", closeFileTab, { ...options, enabled: options.enabled && viewing !== null && viewing !== "terminal", outsideTerminal: true, actionId: "close-file-tab" });
  // the key never reaches the shell of the terminal tab on screen, and a held key closes one tab only (reference:
  // terminal-workspace-keydown.ts:207-215)
  useHotkey("ctrl+w", e => { if (!e.repeat) closeFileTab(); }, { ...options, enabled: options.enabled && viewing === "terminal", actionId: "close-file-tab" });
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
  useHotkey("ctrl+t", newTerminalHere, { ...options, actionId: "new-terminal" });
}
