import type { DescribedError } from "../../ipc/errorText";
import { ErrorMessage } from "../../ui/ErrorState";
import type { CleanupPreview } from "../../bindings/CleanupPreview";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import { Tooltip } from "../../ui/Tooltip";

/** S-SE-13: this snapshot, not a background scan, is what the user approves for removal. */
export function CandidateDialog({ preview, busy, error, needsConfirmation, onKeep, onRun, onConfirm, onClose }: {
  preview: CleanupPreview; busy: boolean; error: string | DescribedError; needsConfirmation: boolean;
  onKeep(id: string): void; onRun(): void; onConfirm(): void; onClose(): void;
}) {
  const t = useT();
  const sessions = useSessions(s => s.byId);
  const title = (id: string) => sessions[id]?.title || t("settings.wc.unknownSession");
  return <Modal title={t("settings.wc.review")} description={t("settings.wc.confirmDescription")} size="list"
    closeLabel={busy ? undefined : t("common.close")} onClose={() => { if (!busy) onClose(); }}
    footer={<>
      <button type="button" className="btn btn-outline" autoFocus disabled={busy} onClick={onClose}>{t("common.cancel")}</button>
      {needsConfirmation && <button type="button" className="btn btn-outline" disabled={busy} aria-busy={busy} onClick={onConfirm}>{t("settings.wc.confirm")}</button>}
      <button type="button" className="btn btn-destructive" disabled={busy || !preview.remove.length} aria-busy={busy} onClick={onRun}><Icon name="trash" />{t("settings.wc.clean")}</button>
    </>}>
    <div className="cleanup-candidates" aria-busy={busy}>
      <h3>{t("settings.wc.remove", { count: preview.remove.length })}</h3>
      {!preview.remove.length && <p className="settings-description">{t("settings.wc.empty")}</p>}
      <ul className="cleanup-list">{preview.remove.map(candidate => <li className="cleanup-item" key={candidate.session_id}>
        <div className="cleanup-item-content">
          <Tooltip content={title(candidate.session_id)}><span className="cleanup-title">{title(candidate.session_id)}</span></Tooltip>
          <Tooltip content={candidate.branch}><span className="cleanup-branch">{candidate.branch}</span></Tooltip>
          <Tooltip content={candidate.worktree_path}><span className="cleanup-path">{candidate.worktree_path}</span></Tooltip>
          <div className="cleanup-reasons">{candidate.reasons.map(reason => <span className="badge badge-outline" key={reason}>{t(`settings.wc.reason.${reason}`)}</span>)}</div>
        </div>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} aria-label={t("settings.wc.keepName", { name: title(candidate.session_id) })} onClick={() => onKeep(candidate.session_id)}><Icon name="pin" size={14} />{t("settings.wc.keep")}</button>
      </li>)}</ul>
      <h3>{t("settings.wc.kept", { count: preview.kept.length })}</h3>
      <ul className="cleanup-list">{preview.kept.map(kept => <li className="cleanup-item" key={kept.session_id}>
        <div className="cleanup-item-content"><Tooltip content={title(kept.session_id)}><span className="cleanup-title">{title(kept.session_id)}</span></Tooltip><span className="settings-description">{t(`settings.wc.cause.${kept.cause}`)}</span></div>
      </li>)}</ul>
    </div>
    {error && <div className="settings-error" role="alert"><Icon name="alert" size={14} /><ErrorMessage error={error} /></div>}
  </Modal>;
}
