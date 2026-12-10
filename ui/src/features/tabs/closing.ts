import { create } from "zustand";
import type { Session } from "../../bindings/Session";
import type { Key } from "../../i18n";
import { currentApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { sessionTab } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { BUSY } from "../sidebar/SleepConfirm";
import { runBulk, useBulkSleep } from "../sidebar/bulkSleep";
import { CAN_SLEEP, runningWorkers } from "../sidebar/SessionMenu";
import { sleepLead } from "../team/StopLeadDialog";

/**
 * The question a closing tab waits on: the sleep of a turn in flight or of a terminal's agent (S-SE-10), or what a lead's
 * workers do (S-TEAM-9). `text` replaces the question's own sentence.
 */
export const useClosing = create<{ asking: { id: string; kind: "sleep" | "stop"; text?: Key } | null }>()(() => ({ asking: null }));
resetters.push(() => useClosing.setState({ asking: null }));

const fail = (error: unknown) => flash(describeError(error));

/**
 * S-SE-10 (M31-T10): a local Claude or Codex terminal session runs its agent even while it waits at its prompt, so closing
 * the tab ends it. The sentence says whether the agent continues its conversation when woken (S-TM-7); else nothing.
 */
function endsAgent(session: Session): Key | undefined {
  if (session.mode !== "terminal" || session.host_id !== "local" || session.agent === "blank") return undefined;
  return session.agent === "claude" ? "m31t10.endsClaude" : "m31t10.endsCodex";
}

/**
 * What every way of closing a tab runs (×, middle-click, Delete, the palette's "Đóng tab", the close-tab key): the questions
 * of the Sleep entry points, then the sleep, then the tab goes (S-SH-4). A session with nothing to end just loses its tab.
 */
export function requestCloseTab(id: string): void {
  if (sessionTab(id)?.pinned) return;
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
  const text = endsAgent(session);
  if (confirm && (BUSY.includes(session.state) || text)) {
    useClosing.setState({ asking: { id, kind: "sleep", text } });
    return;
  }
  void sleepThenClose(id);
}

/** The sidebar's bulk Sleep flow also closes tabs after a successful sleep or when there is no process to end. */
export function requestCloseTabs(ids: string[]): void {
  const { busy, question } = useBulkSleep.getState();
  if (busy || question) return;
  const sessions = useSessions.getState().byId;
  // S-SH-7: a pinned tab stays (M28-T07: the tab can be in any workspace)
  const targets = [...new Set(ids)].filter(id => sessionTab(id)?.pinned === false);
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
      const latest = useSessions.getState().byId;
      useUi.getState().closeTabs(targets.filter(id => {
        if (sessionTab(id)?.pinned !== false) return false;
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
    if (!sessionTab(id)?.pinned) useUi.getState().closeTab(id);
  }).catch(fail);
}

/** A lead's answer: its workers stop with it, or only the lead sleeps. */
export function stopLeadThenClose(id: string, stopWorkers: boolean): Promise<void> {
  return sleepLead(currentApi(), id, stopWorkers).then(slept => {
    useSessions.getState().upsert(slept);
    if (!sessionTab(id)?.pinned) useUi.getState().closeTab(id);
  }).catch(fail);
}
