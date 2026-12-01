import { create } from "zustand";
import { currentApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { BUSY } from "../sidebar/SleepConfirm";
import { CAN_SLEEP, runningWorkers } from "../sidebar/SessionMenu";
import { sleepLead } from "../team/StopLeadDialog";

/** The question a closing tab waits on: the sleep of a turn in flight (S-SE-10), or what a lead's workers do (S-TEAM-9). */
export const useClosing = create<{ asking: { id: string; kind: "sleep" | "stop" } | null }>()(() => ({ asking: null }));
resetters.push(() => useClosing.setState({ asking: null }));

const fail = (error: unknown) => flash(describeError(error));

/**
 * What every way of closing a tab runs (×, middle-click, Delete, the palette's "Đóng tab", the close-tab key): the questions
 * of the Sleep entry points, then the sleep, then the tab goes (S-SH-4). A session with nothing to end just loses its tab.
 */
export function requestCloseTab(id: string): void {
  const sessions = useSessions.getState().byId;
  const session = sessions[id];
  if (!session || !CAN_SLEEP.includes(session.state)) {
    useUi.getState().closeTab(id);
    return;
  }
  if (runningWorkers(sessions, id).length > 0) {
    useClosing.setState({ asking: { id, kind: "stop" } });
    return;
  }
  const confirm = useSettings.getState().settings?.general.confirm_close_running ?? SETTINGS_BLOCK_DEFAULTS.general.confirm_close_running;
  if (confirm && BUSY.includes(session.state)) {
    useClosing.setState({ asking: { id, kind: "sleep" } });
    return;
  }
  void sleepThenClose(id);
}

/** The sleep has worked, so the tab goes; a sleep that failed leaves it and says why. */
export function sleepThenClose(id: string): Promise<void> {
  return currentApi().sessionSleep(id).then(slept => {
    useSessions.getState().upsert(slept);
    useUi.getState().closeTab(id);
  }).catch(fail);
}

/** A lead's answer: its workers stop with it, or only the lead sleeps. */
export function stopLeadThenClose(id: string, stopWorkers: boolean): Promise<void> {
  return sleepLead(currentApi(), id, stopWorkers).then(slept => {
    useSessions.getState().upsert(slept);
    useUi.getState().closeTab(id);
  }).catch(fail);
}
