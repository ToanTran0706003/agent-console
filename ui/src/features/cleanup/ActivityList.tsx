import { describeError } from "../../ipc/errorText";
import { ErrorMessage } from "../../ui/ErrorState";
import type { CleanupRun } from "../../bindings/CleanupRun";
import { formatDateTime, useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { formatSize } from "../files/tree";
import { Disclosure } from "../../next/settings/primitives/Disclosure";

/** S-SE-13: receipts are supplied newest first by the core; errors keep the session title when available. */
export function ActivityList({ runs }: { runs: CleanupRun[] }) {
  const t = useT();
  const language = useUi(s => s.language);
  const sessions = useSessions(s => s.byId);
  if (!runs.length) return <p className="settings-description settings-empty">{t("settings.wc.never")}</p>;
  const formatter = new Intl.DateTimeFormat(language === "vi" ? "vi-VN" : "en-US", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
  return <div className="cleanup-activity">{runs.map((run, index) => {
    const failure = run.error ? describeError(run.error) : null;
    return <div key={`${run.at}-${index}`}>
    {failure && <div className="settings-error" role="status"><Icon name="alert" size={14} /><ErrorMessage error={{ ...failure, title: t("settings.wc.runError", { when: formatDateTime(run.at), error: failure.title }) }} /></div>}
    <Disclosure defaultOpen={index === 0}
    title={`${formatter.format(new Date(run.at))} · ${t(`settings.wc.trigger.${run.trigger}`)} · ${run.error ? `${t("settings.wc.couldNotFinish")} · ` : ""}${t("settings.wc.summary", { removed: run.removed.length, kept: run.kept_count, failed: run.errors.length })}`}>
    {!!run.removed.length && <><h4>{t("settings.wc.removed", { count: run.removed.length })}</h4><ul className="cleanup-list">{run.removed.map(removed => {
      const title = removed.title.trim() || removed.branch.trim() || removed.session_id;
      return <li className="cleanup-receipt" key={removed.session_id}>
        <span>{title}</span>
        {removed.branch && removed.branch !== title && <span className="cleanup-receipt-branch">{removed.branch}</span>}
        {removed.project && <span className="settings-description">{removed.project}</span>}
        <div className="cleanup-reasons">{removed.reasons.map(reason => <span className="badge badge-outline" key={reason}>{t(`settings.wc.reason.${reason}`)}</span>)}</div>
        <span className="settings-description">{removed.freed_bytes === null ? t("settings.wc.sizeUnavailable") : t("settings.wc.freed", { size: formatSize(removed.freed_bytes, language) })}</span>
      </li>;
    })}</ul></>}
    <p className="settings-description">{t("settings.wc.kept", { count: run.kept_count })}</p>
    {!!run.errors.length && <><h4>{t("settings.wc.failed", { count: run.errors.length })}</h4><ul className="cleanup-list">{run.errors.map(error => <li className="cleanup-receipt" key={error.session_id}><span>{sessions[error.session_id]?.title || t("settings.wc.unknownSession")}</span><div className="settings-error"><ErrorMessage error={describeError(error.error)} /></div></li>)}</ul></>}
  </Disclosure></div>;
  })}</div>;
}
