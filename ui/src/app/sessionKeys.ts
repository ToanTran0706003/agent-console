import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { flushSync } from "react-dom";
import { useSessions } from "../state/sessions";
import { sidebarIsCollapsed, useUi } from "../state/ui";
import { composing, useHotkey } from "../ui/hotkeys";
import { anyOpen } from "../ui/overlay";

const SIDEBAR = "nav.sidebar";
const SESSION_CARD = "button[data-session-id]";
const COMPOSER = ".composer textarea";

function sessionCards(container: ParentNode | null) {
  const cards = new Map<string, HTMLButtonElement>();
  for (const card of container?.querySelectorAll<HTMLButtonElement>(SESSION_CARD) ?? []) {
    const id = card.dataset.sessionId!;
    if (!cards.has(id)) cards.set(id, card);
  }
  return cards;
}

/** Show a session. Its message box is keyed by session, so the one holding the cursor is gone after the switch: the new one gets the cursor. */
export function showSession(id: string) {
  const typing = document.activeElement?.matches(COMPOSER);
  flushSync(() => useUi.getState().openSession(id)); // mount the new box now, so it can take the cursor in this same key press
  if (typing) document.querySelector<HTMLTextAreaElement>(COMPOSER)?.focus();
}

function cycleSession(direction: -1 | 1) {
  const ui = useUi.getState();
  const ids = [...sessionCards(document.querySelector(SIDEBAR)).keys()];
  if (!ids.length) return;
  const index = ids.findIndex(id => id === ui.currentSessionId);
  const next = index < 0 ? (direction === 1 ? 0 : ids.length - 1) : (index + direction + ids.length) % ids.length;
  showSession(ids[next]!);
}

function openNumberedSession(index: number) {
  const id = [...sessionCards(document.querySelector(SIDEBAR)).keys()][index];
  if (id !== undefined) showSession(id);
}

function focusButton(card: HTMLButtonElement | undefined | null) {
  card?.focus({ preventScroll: true });
  card?.scrollIntoView?.({ block: "nearest" });
}

function focusSessions() {
  const nav = document.querySelector(SIDEBAR);
  const ui = useUi.getState();
  if (sidebarIsCollapsed(ui)) {
    focusButton(nav?.querySelector<HTMLButtonElement>("button.np"));
    return;
  }
  const cards = sessionCards(nav);
  focusButton((ui.currentSessionId ? cards.get(ui.currentSessionId) : undefined) ?? cards.values().next().value);
}

export function onSessionListKeyDown(
  event: ReactKeyboardEvent<HTMLDivElement>,
  openDialog: (action: "edit" | "delete", card: HTMLButtonElement) => void,
) {
  const { key, target } = event;
  if (event.defaultPrevented || composing(event) || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (!(target instanceof HTMLButtonElement) || !target.matches(SESSION_CARD)) return;
  if (key === "F2" || key === "Delete") {
    if (anyOpen()) return;
    event.preventDefault();
    openDialog(key === "F2" ? "edit" : "delete", target);
    return;
  }
  if (key !== "ArrowDown" && key !== "ArrowUp" && key !== "Home" && key !== "End") return;

  const cards = sessionCards(event.currentTarget);
  const ids = [...cards.keys()];
  const index = ids.indexOf(target.dataset.sessionId!);
  const next = key === "Home" ? 0 : key === "End" ? ids.length - 1 : index + (key === "ArrowDown" ? 1 : -1);
  event.preventDefault();
  const id = ids[next];
  if (id !== undefined) focusButton(cards.get(id));
}

function openCreateForAgent(agent: "claude" | "codex") {
  const ui = useUi.getState();
  const sid = ui.currentSessionId;
  ui.openCreate({ agent, projectId: sid ? useSessions.getState().byId[sid]?.project_id : undefined });
}

export function useSessionKeys(ready: boolean, inSettings: boolean) {
  const options = { enabled: ready && !inSettings, allowInInput: true };
  useHotkey("ctrl+shift+arrowup", () => cycleSession(-1), options);
  useHotkey("ctrl+shift+arrowdown", () => cycleSession(1), options);
  useHotkey("alt+1", () => openNumberedSession(0), options);
  useHotkey("alt+2", () => openNumberedSession(1), options);
  useHotkey("alt+3", () => openNumberedSession(2), options);
  useHotkey("alt+4", () => openNumberedSession(3), options);
  useHotkey("alt+5", () => openNumberedSession(4), options);
  useHotkey("alt+6", () => openNumberedSession(5), options);
  useHotkey("alt+7", () => openNumberedSession(6), options);
  useHotkey("alt+8", () => openNumberedSession(7), options);
  useHotkey("alt+9", () => openNumberedSession(8), options);
  useHotkey("ctrl+shift+0", focusSessions, options);
  useHotkey("", () => openCreateForAgent("claude"), { enabled: ready, allowInInput: true, actionId: "new-claude-session" });
  useHotkey("", () => openCreateForAgent("codex"), { enabled: ready, allowInInput: true, actionId: "new-codex-session" });
}
