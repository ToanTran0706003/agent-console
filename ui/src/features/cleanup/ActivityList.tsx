import type { CleanupRun } from "../../bindings/CleanupRun";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { Disclosure } from "../settings/primitives/Disclosure";

/** S-SE-13: receipts are supplied newest first by the core; errors keep the session title when available. */
export function ActivityList({ runs }: { runs: CleanupRun[] }) {
  const t = useT();
  const language = useUi(s => s.language);
  const sessions = useSessions(s => s.byId);
  if (!runs.length) return <p className="settings-description settings-empty">{t("settings.wc.never")}</p>;
  const formatter = new Intl.DateTimeFormat(language === "vi" ? "vi-VN" : "en-US", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
  return <div className="cleanup-activity">{runs.map((run, index) => <Disclosure key={`${run.at}-${index}`} defaultOpen={index === 0}
    title={`${formatter.format(new Date(run.at))} · ${t(`settings.wc.trigger.${run.trigger}`)} · ${t("settings.wc.summary", { removed: run.removed.length, kept: run.kept_count, failed: run.errors.length })}`}>
    {!!run.removed.length && <><h4>{t("settings.wc.removed", { count: run.removed.length })}</h4><ul className="cleanup-list">{run.removed.map(removed => <li className="cleanup-receipt" key={removed.session_id}>{sessions[removed.session_id]?.title && <span>{sessions[removed.session_id]?.title}</span>}<span className="cleanup-receipt-branch">{removed.branch}</span></li>)}</ul></>}
    <p className="settings-description">{t("settings.wc.kept", { count: run.kept_count })}</p>
    {!!run.errors.length && <><h4>{t("settings.wc.failed", { count: run.errors.length })}</h4><ul className="cleanup-list">{run.errors.map(error => <li className="cleanup-receipt" key={error.session_id}><span>{sessions[error.session_id]?.title || t("settings.wc.unknownSession")}</span><span className="settings-error">{error.error}</span></li>)}</ul></>}
  </Disclosure>)}</div>;
}
