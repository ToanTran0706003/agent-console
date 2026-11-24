import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import type { DraftResult } from "../../bindings/DraftResult";
import type { Project } from "../../bindings/Project";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useLedgerEdits } from "../../state/ledgerEdits";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { Modal } from "../../ui/Modal";
import { Tabs } from "../../ui/Tabs";
import { Icon } from "../../ui/Icon";
import { ErrorMessage, ErrorState } from "../../ui/ErrorState";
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
  const [fallbackProjects, setFallbackProjects] = useState<Project[]>([]);
  const [result, setResult] = useState<DraftResult | null>(null);
  const edited = useLedgerEdits(s => Object.hasOwn(s.bySession, sessionId) ? s.bySession[sessionId] : undefined);
  const body = (edited?.draftId === result?.draft.id ? edited?.text : undefined) ?? result?.draft.body_md ?? "";
  const [drafting, setDrafting] = useState(true);
  const [draftRequest, setDraftRequest] = useState({ fresh: false, restoreFocus: false });
  const [confirming, setConfirming] = useState(false);
  const warningId = useId();
  const redraftButton = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const editor = useRef<HTMLTextAreaElement>(null);
  const review = useRef<HTMLDivElement>(null);
  const restoreFocus = useRef(false);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  const projectId = result?.draft.project_id;
  const path = ledgerPath(projects.length ? projects : fallbackProjects, projectId);
  const ticket = result?.draft.ticket ?? session?.ticket ?? "";

  useEffect(() => {
    let live = true;
    async function load() {
      try {
        if (!useProjects.getState().projects.length) {
          const list = await api.projectsList();
          if (!live) return;
          setFallbackProjects(list);
        }
        const r = await api.ledgerDraft(sessionId, draftRequest.fresh);
        if (!live) return;
        const edits = useLedgerEdits.getState();
        const previous = Object.hasOwn(edits.bySession, sessionId) ? edits.bySession[sessionId] : undefined;
        if (previous && previous.draftId !== r.draft.id) edits.remove(sessionId, previous.draftId);
        setResult(r);
        restoreFocus.current = draftRequest.restoreFocus;
      } catch (e) {
        if (live) {
          setError(describeError(e));
          restoreFocus.current = true;
        }
      } finally {
        if (live) setDrafting(false);
      }
    }
    void load();
    return () => { live = false; };
  }, [api, sessionId, draftRequest]);

  useLayoutEffect(() => {
    if (drafting || !restoreFocus.current) return;
    restoreFocus.current = false;
    if (error) (result ? redraftButton : retryButton).current?.focus();
    else if (preview) review.current?.querySelector<HTMLButtonElement>('[role="tab"][aria-selected="true"]')?.focus();
    else editor.current?.focus();
  }, [drafting, error, preview, result]);

  function requestDraft(fresh: boolean) {
    setConfirming(false);
    setError(null);
    setDrafting(true);
    setDraftRequest({ fresh, restoreFocus: true });
  }

  function cancelRedraft() {
    setConfirming(false);
    redraftButton.current?.focus();
  }

  async function finish(write: boolean) {
    if (!result || busy) return;
    setBusy(true);
    setError(null);
    try {
      if (write) {
        const currentProjects = useProjects.getState().projects;
        const writePath = ledgerPath(currentProjects.length ? currentProjects : fallbackProjects, result.draft.project_id);
        await api.ledgerWrite(result.draft.id, body);
        flash(t("ledger.written", { path: writePath }));
      } else {
        await api.ledgerDiscard(result.draft.id);
      }
      useLedgerEdits.getState().remove(sessionId, result.draft.id);
      onClose();
    } catch (e) { setError(describeError(e)); }
    finally { setBusy(false); }
  }

  const blocked = busy || drafting;
  return <Modal title={t("ledger.title", { ticket })} size="list" description={path ? t("ledger.destination", { path }) : undefined}
    onClose={onClose} onDismiss={confirming ? cancelRedraft : undefined}
    closeLabel={t("common.close")} closeDisabled={busy || (drafting && result !== null)}
    footer={<>
      {confirming && <>
        <span id={warningId} role="status" className="modal-description">{t("ledger.replaceDraft")}</span>
        <button type="button" className="btn btn-outline" autoFocus onClick={cancelRedraft}>{t("ledger.keepEditedDraft")}</button>
      </>}
      {result && <button ref={redraftButton} type="button" className={confirming ? "btn btn-default" : "btn btn-ghost"} disabled={blocked}
        aria-describedby={confirming ? warningId : undefined}
        onClick={() => body !== result.draft.body_md && !confirming ? setConfirming(true) : requestDraft(true)}>{t("ledger.redraft")}</button>}
      {!confirming && <>
        <button type="button" className="btn btn-outline" disabled={!result || blocked} onClick={() => void finish(false)}>{t("ledger.discard")}</button>
        <button type="button" className="btn btn-default" disabled={!result || blocked || !body.trim()} onClick={() => void finish(true)}>{t("ledger.write")}</button>
      </>}
    </>}>
    {drafting ? <p role="status" className="ledger-drafting"><span className="ledger-spinner" aria-hidden="true" />{t("ledger.drafting")}</p> : null}
    {result ? <div ref={review} className="ledger-review">
      {result.source !== "saved" && <p className={result.source === "template" ? "ledger-fallback" : ""}>{result.source === "agent" ? t("ledger.source.agent") : result.note ?? t("ledger.source.template")}</p>}
      <Tabs className="ledger-tabs" label={t("ledger.title", { ticket })} value={preview ? "preview" : "edit"} onChange={value => setPreview(value === "preview")}
        items={[{ value: "edit", label: t("ledger.edit") }, { value: "preview", label: t("ledger.preview") }]} />
      {preview ? <div className="ledger-preview"><ReactMarkdown remarkPlugins={[remarkGfm]}>{body}</ReactMarkdown></div> :
        <textarea ref={editor} className="textarea ledger-editor" aria-label={t("ledger.title", { ticket })} rows={18} value={body} disabled={blocked || confirming}
          onChange={e => useLedgerEdits.getState().set(sessionId, result.draft.id, e.target.value)} />}
    </div> : null}
    {error !== null && (result
      ? <div role="alert" className="modal-error"><Icon name="alert" size={16} /><ErrorMessage error={error} /></div>
      : <ErrorState title={t("error.ledgerLoad")} error={error} onRetry={() => requestDraft(false)} retryRef={retryButton} />)}
  </Modal>;
}

function ledgerPath(projects: Project[], projectId: string | undefined): string {
  return projects.find(project => project.id === projectId)?.config.ledger?.path ?? "";
}
