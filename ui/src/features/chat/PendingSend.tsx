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

// Typing the next draft and streamed agent text leave this message and its live region alone.
const PendingRow = memo(function PendingRow({ sessionId, sending }: { sessionId: string; sending: Sending }) {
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
    <div className="pending-send" data-pending-send={sending.expect} style={sending.expect === "queue" ? { paddingBottom: 8 } : undefined}>
      <div style={{ "--foreground": "var(--muted-foreground)" } as CSSProperties}>
        <MessageBubble sessionId={sessionId} side="mine" text={sending.draft.text.trim()} attachments={sending.draft.attachments} first last />
      </div>
      <div className="tr-row mine">
        <div style={{ maxWidth: "85%", color: "var(--muted-foreground)", fontSize: 12 }}>
          <div role="status" aria-live="polite">{sending.uncertain ? t("rs.send.uncertain") : shownAt === sending.startedAt ? t("rs.send.sending") : null}</div>
          {sending.uncertain ? <>
            <p style={{ margin: "4px 0" }}>{t("rs.send.uncertainHint")}</p>
            <button type="button" className="btn btn-default btn-sm" onClick={retry}>{t("rs.send.retry")}</button>{" "}
            <button type="button" className="btn btn-outline btn-sm" onClick={e => {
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
      </div>
    </div>
  );
});
