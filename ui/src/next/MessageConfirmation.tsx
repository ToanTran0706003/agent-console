import { useEffect, useState } from "react";
import { baseName } from "../features/chat/MessageBubble";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { useSessions } from "../state/sessions";
import { Modal } from "../ui/Modal";
import "./Queue.css";

export function MessageConfirmation(props: {
  action: string;
  sessionId: string;
  attachments: string[];
  transcriptSeq?: number;
  detail: string;
  message?: string;
  destructive?: boolean;
  disabled?: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const api = useApi();
  const t = useT();
  const { sessionId, transcriptSeq } = props;
  const session = useSessions(s => s.byId[sessionId]);
  const [lookup, setLookup] = useState<{ sessionId: string; seq: number; attachments: string[] | null }>();
  useEffect(() => {
    if (transcriptSeq === undefined) return;
    let current = true;
    void api.sessionTranscriptItem(sessionId, transcriptSeq).then(({ seq, event }) => {
      if (current) setLookup({ sessionId, seq: transcriptSeq,
        attachments: seq === transcriptSeq && event.type === "user_message" ? event.attachments : null });
    }, () => {
      if (current) setLookup({ sessionId, seq: transcriptSeq, attachments: null });
    });
    return () => { current = false; };
  }, [api, sessionId, transcriptSeq]);
  const attachments = transcriptSeq === undefined ? props.attachments
    : lookup?.sessionId === sessionId && lookup.seq === transcriptSeq ? lookup.attachments : undefined;
  return (
    <Modal title={props.action} description={props.detail} role="alertdialog" size="confirm" onClose={props.onClose}
      footer={<>
        <button type="button" className="btn btn-outline" onClick={props.onClose}>{t("common.cancel")}</button>
        <button type="button" className={`btn ${props.destructive ? "btn-destructive" : "btn-default"}`}
          disabled={props.disabled || !attachments} onClick={props.onConfirm}>{props.action}</button>
      </>}>
      <dl className="message-confirmation">
        <dt>{t("next.queue.destination")}</dt>
        <dd>{session?.title ?? props.sessionId}</dd>
        {session?.cwd && <dd translate="no">{session.cwd}</dd>}
        {attachments && attachments.length > 0 && <>
          <dt>{t("next.queue.attachments")}</dt>
          <dd><ul>{attachments.map(path => <li key={path} title={path} translate="no">{baseName(path)}</li>)}</ul></dd>
        </>}
      </dl>
      {attachments === undefined && <p role="status">{t("next.queue.loadingAttachments")}</p>}
      {attachments === null && <p role="alert">{t("next.queue.attachmentsUnavailable")}</p>}
      {props.message && <p className="message-confirmation-preview" title={props.message}>{props.message}</p>}
    </Modal>
  );
}
