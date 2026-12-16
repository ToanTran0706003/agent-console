import { useEffect, useState } from "react";
import type { HandoffPreview } from "../bindings/HandoffPreview";
import type { Session } from "../bindings/Session";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useSessions } from "../state/sessions";
import { Modal } from "../ui/Modal";
import { flash } from "../ui/flash";

export function Handoff({ session, close }: { session: Session; close: () => void }) {
  const api = useApi();
  const t = useT();
  const [attempt, retry] = useState(0);
  const [preview, show] = useState<HandoffPreview>();
  const [brief, edit] = useState("");
  const [error, fail] = useState("");
  const [busy, lock] = useState(false);
  const target = session.agent === "claude" ? "codex" : "claude";
  useEffect(() => {
    let live = true;
    fail("");
    void api.handoffPreview(session.id, { agent: target, account_id: null }, {
      original_request: t("next.chat.original"), done_by: t("next.chat.done"), changes: t("next.chat.changes"),
      next_step: t("next.chat.next"), since_other: t("next.chat.since"), ran: t("next.chat.ran"), uncommitted: t("next.chat.uncommitted"),
    }).then(value => {
      if (live) { show(value); edit(value.brief); }
    }, e => { if (live) fail(describeError(e).title); });
    return () => { live = false; };
  }, [api, target, session.id, attempt, t]);

  async function submit() {
    if (!preview || preview.blocked || busy) return;
    lock(true);
    fail("");
    try {
      const result = await api.sessionSwitchAgent(session.id, { target: preview.target, brief, remind_on_reset: false });
      if (result.kind === "refused") return fail(t("next.chat." + result.block));
      useSessions.getState().upsert(result.session);
      if (result.kind === "resume_failed") flash(t("next.chat.resumeFailed"), { kind: "warning" });
      close();
    } catch (e) { fail(describeError(e).title); }
    finally { lock(false); }
  }

  return <Modal variant="palette" title={t("next.chat.switch")} onClose={close} closeDisabled={busy}>
    <div className="handoff">
      <h2>{t("next.chat.switch")} · {t("agent." + target)}</h2>
      {!preview && !error && <p role="status">{t("next.frame.loading")}</p>}
      {preview && (preview.blocked ? <p role="alert">{t("next.chat." + preview.blocked)}</p> : <>
        <p>{t(preview.resume ? "next.chat.resume" : "next.chat.fresh")} · {preview.account_label ?? t("details.accountDefault")}</p>
        <p>{t("mode." + preview.mode_from)} → {t("mode." + preview.mode_to)}</p>
        <p>{t("next.chat.review")}</p>
        {preview.truncated && <p role="alert">{t("next.chat.truncated")}</p>}
        <label>{t("next.chat.brief")}<textarea rows={8} value={brief} disabled={busy} onChange={e => edit(e.target.value)} /></label>
      </>)}
      {error && <p role="alert">{error}</p>}
      <div className="modal-footer">
        <button autoFocus disabled={busy} onClick={close}>{t("common.cancel")}</button>
        {(!preview && error || preview?.blocked) ? <button onClick={() => { show(undefined); retry(attempt + 1); }}>{t("next.frame.retry")}</button>
          : <button className="btn-default" disabled={!preview || busy} aria-busy={busy} onClick={() => void submit()}>{t("next.chat.switch")}</button>}
      </div>
    </div>
  </Modal>;
}
