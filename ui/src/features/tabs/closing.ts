import { create } from "zustand";
import { currentApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { BUSY } from "../sidebar/SleepConfirm";
import { runBulk, useBulkSleep } from "../sidebar/bulkSleep";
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
  if (useTabs.getState().pinned.has(id)) return;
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

/** The sidebar's bulk Sleep flow also closes tabs after a successful sleep or when there is no process to end. */
export function requestCloseTabs(ids: string[]): void {
  const { busy, question } = useBulkSleep.getState();
  if (busy || question) return;
  const { tabs, pinned } = useTabs.getState();
  const sessions = useSessions.getState().byId;
  const requested = new Set(ids);
  const targets = tabs.filter(id => requested.has(id) && !pinned.has(id));
  const sleepable = targets.flatMap(id => {
    const session = sessions[id];
    return session && CAN_SLEEP.includes(session.state) ? [session] : [];
  });
  if (!sleepable.length) {
    useUi.getState().closeTabs(targets);
    return;
  }
  const needsSleep = new Set(sleepable.map(s => s.id));
  runBulk({
    source: "tabs", action: "sleep", sessions: sleepable,
    onComplete: succeeded => {
      const closed = new Set(succeeded);
      const current = useTabs.getState();
      const latest = useSessions.getState().byId;
      useUi.getState().closeTabs(targets.filter(id => {
        if (!current.tabs.includes(id) || current.pinned.has(id)) return false;
        if (needsSleep.has(id)) return closed.has(id);
        const session = latest[id];
        return !session || !CAN_SLEEP.includes(session.state);
      }));
    },
  });
}

/** The sleep has worked, so the tab goes; a sleep that failed leaves it and says why. */
export function sleepThenClose(id: string): Promise<void> {
  return currentApi().sessionSleep(id).then(slept => {
    useSessions.getState().upsert(slept);
    if (!useTabs.getState().pinned.has(id)) useUi.getState().closeTab(id);
  }).catch(fail);
}

/** A lead's answer: its workers stop with it, or only the lead sleeps. */
export function stopLeadThenClose(id: string, stopWorkers: boolean): Promise<void> {
  return sleepLead(currentApi(), id, stopWorkers).then(slept => {
    useSessions.getState().upsert(slept);
    if (!useTabs.getState().pinned.has(id)) useUi.getState().closeTab(id);
  }).catch(fail);
}
