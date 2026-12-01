import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";

/** Ctrl N and the title bar's "+": the Create dialog, for the project of the open session. */
export function openCreateForOpenSession(): void {
  const sid = useUi.getState().currentSessionId;
  useUi.getState().openCreate({ projectId: sid ? useSessions.getState().byId[sid]?.project_id : undefined });
}
