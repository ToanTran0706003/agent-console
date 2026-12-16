import { create } from "zustand";
import { showTab } from "../../app/sessionKeys";
import { resetters } from "../../state/registry";
import { tabById, useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";

// S-SH-4 (M27-T02): the shells of terminal tabs, as the window sees them. A shell runs in the core (`tab:<tab id>`) from the first
// time its tab is shown until its tab closes or it ends; the core says when it ends (`term-ended`).

/**
 * The terminal tabs whose shell ended before anyone typed into it, by tab id, with its exit code: they stay, with "Terminal
 * exited", Close and Restart, as the reference app keeps a fresh shell that failed for diagnosis (reference:
 * `terminal-pane/pty-connection/lifecycle/pane-pty-exit.ts:58-61, 194-199`). Every other end closes its tab.
 */
export const useShellExits = create<Record<string, number | null>>()(() => ({}));
/** The terminal tabs whose shell got a key or a paste since it started (this run: no shell outlives it). */
const typed = new Set<string>();
/** Exiting or restarting invalidates input queued for the previous shell. */
const generations = new Map<string, symbol>();
resetters.push(() => {
  useShellExits.setState({}, true);
  typed.clear();
  generations.clear();
});

export const shellGeneration = (tabId: string) => generations.get(tabId);

/** The writer confirmed input for the shell that received it. */
export function shellTyped(tabId: string): void {
  if (tabById(tabId)) typed.add(tabId);
}

/** Restart: a fresh shell in the same tab, untouched and running. */
export function shellRestarted(tabId: string): void {
  generations.set(tabId, Symbol());
  typed.delete(tabId);
  const { [tabId]: _ended, ...running } = useShellExits.getState();
  useShellExits.setState(running, true);
}

/** `term-ended`: the tab closes, unless nobody typed into its shell. The end of a tab this window no longer has changes nothing. */
export function shellEnded({ tab_id, code }: { tab_id: string; code: number | null }): void {
  if (!tabById(tab_id)) return;
  generations.set(tab_id, Symbol());
  if (typed.delete(tab_id)) useUi.getState().closeFileTabs([tab_id]);
  else useShellExits.setState({ [tab_id]: code });
}

/** Ctrl T, Ctrl Shift T: a new terminal tab of the session's workspace, shown once the core has made it. */
export function newTerminal(sessionId: string, shell?: string): void {
  void useTabs.getState().openTerminal(sessionId, shell).then(tab => {
    if (tab) showTab(tab);
  });
}
