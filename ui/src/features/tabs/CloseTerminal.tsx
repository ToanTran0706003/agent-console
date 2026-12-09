import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { useT } from "../../i18n";
import { currentApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { resetters } from "../../state/registry";
import { useSettings } from "../../state/settings";
import { tabById } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Modal } from "../../ui/Modal";

// S-SH-4 (M27-T02): closing a terminal tab whose shell runs a command asks first, as the reference app's running-terminal close
// guard does (`terminal/tab-lifecycle/running-terminal-close-guard.ts:57-135`). The Settings › Chung switch of the agent tabs
// (`general.confirm_close_running`) turns it off, as the reference app has one switch for both.

/** How long the core's answer is waited for (the reference app's `RUNNING_CLOSE_PROBE_TIMEOUT_MS`): silence cannot tell, so it asks. */
const PROBE_MS = 4000;
/** A question that took the place of the one answered ignores clicks this long, so a double click cannot answer it unseen. */
const NEXT_QUESTION_GUARD_MS = 350;

/** The terminal tabs waiting for an answer, the shown question first: a bulk close asks for each in turn. */
export const useTerminalCloses = create<string[]>()(() => []);
let answerableAt = 0;
resetters.push(() => {
  useTerminalCloses.setState([], true);
  answerableAt = 0;
});

const confirmRunning = () => useSettings.getState().settings?.general.confirm_close_running ?? SETTINGS_BLOCK_DEFAULTS.general.confirm_close_running;
const close = (ids: string[]) => {
  if (ids.length) useUi.getState().closeFileTabs(ids);
};

/** Whether the tab's shell runs a command. A probe that fails or does not answer in time cannot tell, which counts as yes. */
function runsWork(tabId: string): Promise<boolean> {
  return new Promise(resolve => {
    const timer = setTimeout(() => resolve(true), PROBE_MS);
    void currentApi().termRunningWork(tabId).catch(() => true).then(busy => {
      clearTimeout(timer);
      resolve(busy);
    });
  });
}

/**
 * Every way of closing terminal tabs (×, middle-click, Delete, the menus, Ctrl W, the bulk closes): with the switch off they go at
 * once; otherwise each whose shell runs a command, or whose shell the core cannot read, waits for its question, and the others go.
 */
export function closeTerminals(ids: string[]): void {
  if (!confirmRunning()) return close(ids);
  for (const id of ids) {
    void runsWork(id).then(busy => {
      // the tab can have gone meanwhile, and the switch can have been turned off by an answer
      if (!tabById(id)) return;
      if (!busy || !confirmRunning()) return close([id]);
      useTerminalCloses.setState(queue => (queue.includes(id) ? queue : [...queue, id]), true);
    });
  }
}

/** Turns the switch off, as "Không hỏi lại" says. */
function stopAsking(): void {
  const general = useSettings.getState().settings?.general ?? SETTINGS_BLOCK_DEFAULTS.general;
  void currentApi().settingsSet({ general: { ...general, confirm_close_running: false } })
    .then(saved => useSettings.getState().set(saved))
    .catch(error => flash(describeError(error)));
}

/** The shown question's answer: Huỷ keeps the tab; "Dừng và đóng" closes it, and with "Không hỏi lại" every waiting one too. */
function answer(stop: boolean, dontAsk = false): void {
  const [shown, ...rest] = useTerminalCloses.getState();
  if (shown === undefined || Date.now() < answerableAt) return;
  if (stop && dontAsk) {
    useTerminalCloses.setState([], true);
    answerableAt = 0;
    stopAsking();
    return close([shown, ...rest]);
  }
  useTerminalCloses.setState(rest, true);
  answerableAt = rest.length ? Date.now() + NEXT_QUESTION_GUARD_MS : 0;
  if (stop) close([shown]);
}

/** The question, one tab at a time, as the reference app's (`CloseTerminalDialog.tsx:124-205`, the command kind). */
export function CloseTerminalDialog() {
  const shown = useTerminalCloses(queue => queue[0]);
  // a new question starts with "Không hỏi lại" unticked
  return shown === undefined ? null : <Question key={shown} />;
}

function Question() {
  const t = useT();
  const [dontAsk, setDontAsk] = useState(false);
  const cancel = useRef<HTMLButtonElement>(null);
  // Huỷ holds the keyboard, as the reference app's `initialFocus="cancel"`; the dialog's own first focus is "Không hỏi lại"
  useEffect(() => cancel.current?.focus(), []);
  return <Modal role="alertdialog" size="confirm" title={t("term.stopTitle")} onClose={() => answer(false)} footer={<>
    <label className="term-close-again">
      <input type="checkbox" className="checkbox" checked={dontAsk} onChange={e => setDontAsk(e.target.checked)} />
      {t("term.dontAsk")}
    </label>
    <button ref={cancel} type="button" className="btn btn-outline" onClick={() => answer(false)}>{t("common.cancel")}</button>
    <button type="button" className="btn btn-destructive" onClick={() => answer(true, dontAsk)}>{t("term.stopAndClose")}</button>
  </>}>{null}</Modal>;
}
