import { memo, useEffect, useState } from "react";
import { MessageBubble } from "../features/chat/MessageBubble";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { useQueue } from "../state/queue";
import { deliver, SENDING_LABEL_AFTER_MS } from "../state/send";
import { useUnsent, type Sending } from "../state/unsent";
import { Icon } from "../ui/Icon";
import { SendAgainButton } from "./Delivery";

export function PendingSend(props: { sessionId: string; placement: "transcript" | "queue" }) {
  const sending = useUnsent(s => s.sendingBySession[props.sessionId]);
  return sending?.expect === props.placement
    ? <PendingRow key={sending.clientId} sessionId={props.sessionId} sending={sending} /> : null;
}

// Typing the next draft and streamed agent text leave this message alone.
const PendingRow = memo(function PendingRow({ sessionId, sending }: { sessionId: string; sending: Sending }) {
  return <div className="pending-send" data-pending-send={sending.expect}>
    <div className="pending-send-preview">
      <MessageBubble sessionId={sessionId} side="mine" text={sending.draft.text.trim()} attachments={sending.draft.attachments} first last />
    </div>
  </div>;
});

export function PendingSendStatus(props: { sessionId: string; busy?: boolean; blocked?: boolean }) {
  const sending = useUnsent(s => s.sendingBySession[props.sessionId]);
  return sending ? <PendingStatus key={sending.clientId} sessionId={props.sessionId} sending={sending} busy={props.busy} blocked={props.blocked} /> : null;
}

// The delayed live region and retry/edit behavior keep the same message identity after relocation.
const PendingStatus = memo(function PendingStatus({ sessionId, sending, busy, blocked }: { sessionId: string; sending: Sending; busy?: boolean; blocked?: boolean }) {
  const t = useT();
  const api = useApi();
  const recovering = useQueue(s => Boolean(s.mutating[sessionId]));
  const [shownAt, setShownAt] = useState<number | null>(null);
  useEffect(() => {
    if (sending.uncertain) return;
    const timer = setTimeout(() => setShownAt(sending.startedAt), Math.max(0, sending.startedAt + SENDING_LABEL_AFTER_MS - Date.now()));
    return () => clearTimeout(timer);
  }, [sending.startedAt, sending.uncertain]);
  const retry = () => {
    if (blocked) return;
    const state = useUnsent.getState();
    const current = state.sendingBySession[sessionId];
    if (current?.clientId !== sending.clientId || !current.uncertain) return;
    const release = useQueue.getState().beginMutation(sessionId);
    if (!release) return;
    useUnsent.setState({ sendingBySession: { ...state.sendingBySession,
      [sessionId]: { ...current, uncertain: false, startedAt: Date.now() } } });
    void deliver(api, sessionId).finally(release);
  };
  return (
    <div className={sending.uncertain ? "delivery-status" : "pending-send-status"}>
          <span role="status" aria-live="polite" title={sending.uncertain ? t("m33.resendWarning") : undefined}>
            {sending.uncertain && <Icon name="alert" size={14} />}
            {sending.uncertain ? t("next.queue.uncertain") : busy ? t("rs.send.busy") : shownAt === sending.startedAt ? t("rs.send.sending") : null}
            {sending.uncertain ? <span className="sr-only"> {t("m33.resendWarning")}</span> : null}
          </span>
          {sending.uncertain ? <>
            <SendAgainButton sessionId={sessionId} attachments={sending.draft.attachments} disabled={recovering || blocked} onSend={retry} />
            <button type="button" className="btn btn-outline btn-xs" disabled={recovering} onClick={e => {
              const state = useUnsent.getState();
              if (state.sendingBySession[sessionId]?.clientId !== sending.clientId) return;
              const now = state.bySession[sessionId];
              if (state.finishSend(sessionId, sending.draft, {
                text: now?.text ? `${sending.draft.text}\n${now.text}` : sending.draft.text,
                attachments: [...new Set([...sending.draft.attachments, ...(now?.attachments ?? [])])],
              })) e.currentTarget.closest(".chat-body")?.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
            }}>{t("rs.send.edit")}</button>
          </> : null}
    </div>
  );
});
