import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";

/** Ctrl N and the omnibox's last row open Create for the project of the open session. */
export function openCreateForOpenSession(): void {
  const sid = useUi.getState().currentSessionId;
  useUi.getState().openCreate({ projectId: sid ? useSessions.getState().byId[sid]?.project_id : undefined });
}

export function openNewTab(): void {
  useUi.getState().setPaletteOpen(true, "tab");
}
