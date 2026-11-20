import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import type { Api } from "../../ipc/api";
import { composing } from "../../ui/hotkeys";
import { Modal } from "../../ui/Modal";

/**
 * Putting a lead to sleep while its workers run asks what happens to them (S-TEAM-9): Yes, the default, stops them first,
 * No stops only the lead. Esc, the X and a press outside decide nothing. `n` is counted by the caller, live, from the
 * sessions the stop would end; it may fall to 0 while the dialog is open, and Yes stays right (stopping all is idempotent).
 */
export function StopLeadDialog({ n, onChoose, onClose }: { n: number; onChoose(stopWorkers: boolean): void; onClose(): void }) {
  const t = useT();
  return <Modal title={t("team.stopLead.title", { n })} description={t("team.stopLead.description")} size="confirm"
    closeLabel={t("common.close")} onClose={onClose} footer={<>
      <button type="button" className="btn btn-destructive" autoFocus onClick={() => { onChoose(true); onClose(); }} onKeyDown={e => {
        if (composing(e)) return;
        // The Enter that opened this dialog may still be held, and a held key repeats: it must never be the answer.
        if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
      }}>{t("team.stopLead.yes")}</button>
      <button type="button" className="btn btn-outline" onClick={() => { onChoose(false); onClose(); }}>{t("team.stopLead.no")}</button>
    </>}>{null}</Modal>;
}

/** Sleep a lead; with `stopWorkers` its workers are stopped first, and a stop that fails leaves the lead running (the caller shows the error). */
export function sleepLead(api: Api, leadId: string, stopWorkers: boolean): Promise<Session> {
  return stopWorkers ? api.teamStopAll(leadId).then(() => api.sessionSleep(leadId)) : api.sessionSleep(leadId);
}
