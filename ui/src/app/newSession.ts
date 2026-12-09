import { create } from "zustand";
import { resetters } from "../state/registry";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";

/** Ctrl N and the "+" menu's "Worktree mới…" row open Create for the project of the open session. */
export function openCreateForOpenSession(): void {
  const sid = useUi.getState().currentSessionId;
  useUi.getState().openCreate({ projectId: sid ? useSessions.getState().byId[sid]?.project_id : undefined });
}

/**
 * S-SH-6 (M27-T03): whether the "+" menu is open, and what one of its rows runs once it has closed (the palette refuses to open
 * over another overlay, and a dialog gives the keyboard back to what had it when it opened).
 */
export const useNewTabMenu = create<{ open: boolean; after: (() => void) | null }>()(() => ({ open: false, after: null }));
resetters.push(() => useNewTabMenu.setState({ open: false, after: null }));

/** "+" and the "new-tab" action: the new-tab menu under "+". */
export function openNewTab(): void {
  useNewTabMenu.setState({ open: true });
}
