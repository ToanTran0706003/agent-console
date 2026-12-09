import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { flushSync } from "react-dom";
import type { TabRef } from "../bindings/TabRef";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useTabs, workspaceOf } from "../state/tabs";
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

/** Show a tab of any kind: a session's own tab as `showSession` does, a file or diff tab over its session. */
export function showTab(tab: TabRef) {
  if (tab.kind === "session") showSession(tab.session_id);
  else useUi.getState().openTab(tab);
}

function cycleSession(direction: -1 | 1) {
  const ui = useUi.getState();
  const ids = [...sessionCards(document.querySelector(SIDEBAR)).keys()];
  if (!ids.length) return;
  // an agent drawn only as a row of a worktree card (M27-T06b) goes on from that card
  const { byId } = useSessions.getState();
  const worktree = ui.currentSessionId ? byId[ui.currentSessionId]?.worktree?.id : undefined;
  const at = ids.indexOf(ui.currentSessionId ?? "");
  const index = at >= 0 || !worktree ? at : ids.findIndex(id => byId[id]?.worktree?.id === worktree);
  const next = index < 0 ? (direction === 1 ? 0 : ids.length - 1) : (index + direction + ids.length) % ids.length;
  showSession(ids[next]!);
}

/** The core's WorkspaceTabs key for a shared workspace, even if this session has no tab in it. */
function sharedWorkspaceKey(id: string): string | undefined {
  const session = useSessions.getState().byId[id];
  if (!session) return;
  if (session.worktree) return `wt:${session.worktree.id}`;
  const project = useProjects.getState().projects.find(project => project.id === session.project_id);
  if (project?.kind === "folder") return `dir:${project.id}@${session.host_id}`;
}

/**
 * Open a session's workspace at the tab it showed last, falling back to the session's own tab. A worktree that several
 * sessions share is one card (M27-T06b), so its last tab is the card's whatever session it belongs to; a folder project's
 * sessions on one host share a workspace but keep one card each, so a card goes to the last tab only when it is its own.
 */
export function openSessionWorkspace(id: string) {
  const key = sharedWorkspaceKey(id);
  const workspace = workspaceOf(id) ?? useTabs.getState().workspaces.find(workspace => workspace.key === key);
  const tab = workspace?.tabs.find(other => other.id === workspace.active) ?? workspace?.tabs[0];
  const { byId } = useSessions.getState();
  const worktree = byId[id]?.worktree?.id;
  // ponytail: "several sessions" counts every loaded one, not only the listed ones the sidebar groups; a filter hiding the
  // other agent leaves a one-session card that still opens the worktree's last tab
  const oneCard = worktree !== undefined && Object.values(byId).some(other => other.id !== id && other.worktree?.id === worktree);
  if (tab && (tab.session_id === id || oneCard)) showTab(tab);
  else showSession(id);
}

/** Ctrl 1–9 (M28-T09): open the workspace of the n-th distinct session in sidebar order. */
function openNumberedWorkspace(index: number) {
  const id = [...sessionCards(document.querySelector(SIDEBAR)).keys()][index];
  if (id !== undefined) openSessionWorkspace(id);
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
  useHotkey("ctrl+1", () => openNumberedWorkspace(0), options);
  useHotkey("ctrl+2", () => openNumberedWorkspace(1), options);
  useHotkey("ctrl+3", () => openNumberedWorkspace(2), options);
  useHotkey("ctrl+4", () => openNumberedWorkspace(3), options);
  useHotkey("ctrl+5", () => openNumberedWorkspace(4), options);
  useHotkey("ctrl+6", () => openNumberedWorkspace(5), options);
  useHotkey("ctrl+7", () => openNumberedWorkspace(6), options);
  useHotkey("ctrl+8", () => openNumberedWorkspace(7), options);
  useHotkey("ctrl+9", () => openNumberedWorkspace(8), options);
  useHotkey("ctrl+shift+0", focusSessions, options);
  useHotkey("", () => openCreateForAgent("claude"), { enabled: ready, allowInInput: true, actionId: "new-claude-session" });
  useHotkey("", () => openCreateForAgent("codex"), { enabled: ready, allowInInput: true, actionId: "new-codex-session" });
}
