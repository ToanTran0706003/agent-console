import { memo, useEffect, useState, type CSSProperties } from "react";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useUnsent, type Sending } from "../../state/unsent";
import { MessageBubble } from "./MessageBubble";
import { deliver, SENDING_LABEL_AFTER_MS } from "./send";

export function PendingSend(props: { sessionId: string; placement: "transcript" | "queue" }) {
  const sending = useUnsent(s => s.sendingBySession[props.sessionId]);
  return sending?.expect === props.placement
    ? <PendingRow key={sending.clientId} sessionId={props.sessionId} sending={sending} /> : null;
}

// Typing the next draft and streamed agent text leave this message alone.
const PendingRow = memo(function PendingRow({ sessionId, sending }: { sessionId: string; sending: Sending }) {
  return <div className="pending-send" data-pending-send={sending.expect} style={sending.expect === "queue" ? { paddingBottom: 8 } : undefined}>
    <div style={{ "--foreground": "var(--muted-foreground)" } as CSSProperties}>
      <MessageBubble sessionId={sessionId} side="mine" text={sending.draft.text.trim()} attachments={sending.draft.attachments} first last />
    </div>
  </div>;
});

export function PendingSendStatus(props: { sessionId: string; busy?: boolean }) {
  const sending = useUnsent(s => s.sendingBySession[props.sessionId]);
  return sending ? <PendingStatus key={sending.clientId} sessionId={props.sessionId} sending={sending} busy={props.busy} /> : null;
}

// The delayed live region and retry/edit behavior keep the same message identity after relocation.
const PendingStatus = memo(function PendingStatus({ sessionId, sending, busy }: { sessionId: string; sending: Sending; busy?: boolean }) {
  const t = useT();
  const api = useApi();
  const [shownAt, setShownAt] = useState<number | null>(null);
  useEffect(() => {
    if (sending.uncertain) return;
    const timer = setTimeout(() => setShownAt(sending.startedAt), Math.max(0, sending.startedAt + SENDING_LABEL_AFTER_MS - Date.now()));
    return () => clearTimeout(timer);
  }, [sending.startedAt, sending.uncertain]);
  const retry = () => {
    const state = useUnsent.getState();
    const current = state.sendingBySession[sessionId];
    if (current?.clientId !== sending.clientId || !current.uncertain) return;
    useUnsent.setState({ sendingBySession: { ...state.sendingBySession,
      [sessionId]: { ...current, uncertain: false, startedAt: Date.now() } } });
    void deliver(api, sessionId);
  };
  return (
    <div className="pending-send-status">
          <span role="status" aria-live="polite" title={sending.uncertain ? t("rs.send.uncertainHint") : undefined}>
            {sending.uncertain ? t("rs.send.uncertain") : busy ? t("rs.send.busy") : shownAt === sending.startedAt ? t("rs.send.sending") : null}
            {sending.uncertain ? <span className="sr-only"> {t("rs.send.uncertainHint")}</span> : null}
          </span>
          {sending.uncertain ? <>
            <button type="button" className="btn btn-default btn-xs" onClick={retry}>{t("rs.send.retry")}</button>
            <button type="button" className="btn btn-outline btn-xs" onClick={e => {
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
