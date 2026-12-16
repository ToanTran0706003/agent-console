import { baseName } from "../features/chat/MessageBubble";
import { useT } from "../i18n";
import { useSessions } from "../state/sessions";
import { Modal } from "../ui/Modal";
import "./Queue.css";

export function MessageConfirmation(props: {
  action: string;
  sessionId: string;
  attachments: string[];
  detail: string;
  message?: string;
  destructive?: boolean;
  disabled?: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const t = useT();
  const session = useSessions(s => s.byId[props.sessionId]);
  return (
    <Modal title={props.action} description={props.detail} role="alertdialog" size="confirm" onClose={props.onClose}
      footer={<>
        <button type="button" className="btn btn-outline" onClick={props.onClose}>{t("common.cancel")}</button>
        <button type="button" className={`btn ${props.destructive ? "btn-destructive" : "btn-default"}`}
          disabled={props.disabled} onClick={props.onConfirm}>{props.action}</button>
      </>}>
      <dl className="message-confirmation">
        <dt>{t("next.queue.destination")}</dt>
        <dd>{session?.title ?? props.sessionId}</dd>
        {session?.cwd && <dd translate="no">{session.cwd}</dd>}
        {props.attachments.length > 0 && <>
          <dt>{t("next.queue.attachments")}</dt>
          <dd><ul>{props.attachments.map(path => <li key={path} title={path} translate="no">{baseName(path)}</li>)}</ul></dd>
        </>}
      </dl>
      {props.message && <p className="message-confirmation-preview" title={props.message}>{props.message}</p>}
    </Modal>
  );
}
