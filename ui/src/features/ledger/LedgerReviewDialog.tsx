import { useEffect, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import type { DraftResult } from "../../bindings/DraftResult";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { Modal } from "../../ui/Modal";
import { Tabs } from "../../ui/Tabs";
import { Icon } from "../../ui/Icon";
import { flash } from "../../ui/flash";
import "./ledger.css";

export function LedgerReviewDialog({ sessionId, onClose }: { sessionId: string; onClose(): void }) {
  return <Review key={sessionId} sessionId={sessionId} onClose={onClose} />;
}

function Review({ sessionId, onClose }: { sessionId: string; onClose(): void }) {
  const api = useApi();
  const t = useT();
  const session = useSessions(s => s.byId[sessionId]);
  const projects = useProjects(s => s.projects);
  const [result, setResult] = useState<DraftResult | null>(null);
  const [body, setBody] = useState("");
  const [drafting, setDrafting] = useState(true);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [path, setPath] = useState("");
  const ticket = result?.draft.ticket ?? session?.ticket ?? "";

  useEffect(() => {
    let live = true;
    Promise.all([api.ledgerDraft(sessionId), projects.length ? Promise.resolve(projects) : api.projectsList()]).then(([r, list]) => {
      if (live) { setResult(r); setBody(r.draft.body_md); setPath(list.find(p => p.id === r.draft.project_id)?.config.ledger?.path ?? ""); setDrafting(false); }
    }, e => { if (live) { setError(errorText(e)); setDrafting(false); } });
    return () => { live = false; };
  }, [api, sessionId]);

  async function finish(write: boolean) {
    if (!result || busy) return;
    setBusy(true);
    setError(null);
    try {
      if (write) {
        await api.ledgerWrite(result.draft.id, body);
        flash(t("ledger.written", { path }));
      } else {
        await api.ledgerDiscard(result.draft.id);
      }
      onClose();
    } catch (e) { setError(errorText(e)); }
    finally { setBusy(false); }
  }

  return <Modal title={t("ledger.title", { ticket })} size="list" onClose={() => { if (!busy) onClose(); }} closeLabel={t("common.close")}
    footer={<>
      <button type="button" className="btn btn-outline" disabled={!result || busy} onClick={() => void finish(false)}>{t("ledger.discard")}</button>
      <button type="button" className="btn btn-default" disabled={!result || busy || !body.trim()} onClick={() => void finish(true)}>{t("ledger.write")}</button>
    </>}>
    {drafting ? <p role="status" className="ledger-drafting"><span className="ledger-spinner" aria-hidden="true" />{t("ledger.drafting")}</p> : null}
    {result ? <div className="ledger-review">
      <p className={result.source === "template" ? "ledger-fallback" : ""}>{result.source === "agent" ? t("ledger.source.agent") : result.note ?? t("ledger.source.template")}</p>
      <Tabs className="ledger-tabs" label={t("ledger.title", { ticket })} value={preview ? "preview" : "edit"} onChange={value => setPreview(value === "preview")}
        items={[{ value: "edit", label: t("ledger.edit") }, { value: "preview", label: t("ledger.preview") }]} />
      {preview ? <div className="ledger-preview"><ReactMarkdown remarkPlugins={[remarkGfm]}>{body}</ReactMarkdown></div> :
        <textarea className="textarea ledger-editor" aria-label={t("ledger.title", { ticket })} rows={18} value={body} disabled={busy} onChange={e => setBody(e.target.value)} />}
    </div> : null}
    {error ? <p role="alert" className="modal-error"><Icon name="alert" size={16} />{error}</p> : null}
  </Modal>;
}
