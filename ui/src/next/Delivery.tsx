import { useCallback, useEffect, useRef, useState } from "react";
import type { DeliveryRow } from "../bindings/DeliveryRow";
import { baseName } from "../features/chat/MessageBubble";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useQueue } from "../state/queue";
import { useUnsent } from "../state/unsent";
import { onWindowResync } from "../state/wire";
import { ErrorMessage } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { MessageConfirmation } from "./MessageConfirmation";

export function useDeliveries(sessionId?: string) {
  const api = useApi();
  const [rows, setRows] = useState<DeliveryRow[]>([]);
  const [error, setError] = useState<{ sessionId: string; cause: DescribedError }>();
  const [loading, setLoading] = useState<string>();
  const revision = useRef(0);
  const refresh = useCallback(async () => {
    if (!sessionId) return;
    const current = ++revision.current;
    setLoading(sessionId);
    try {
      const items = await api.deliveryList(sessionId);
      if (current === revision.current) {
        setRows(items);
        setError(undefined);
      }
    } catch (cause) {
      if (current === revision.current) setError({ sessionId, cause: describeError(cause) });
    } finally {
      if (current === revision.current) setLoading(undefined);
    }
  }, [api, sessionId]);
  useEffect(() => {
    if (!sessionId) return;
    const off = api.on("delivery-changed", e => { if (e.session_id === sessionId) void refresh(); });
    const resync = onWindowResync(api, () => void refresh());
    void refresh();
    return () => { revision.current++; off(); resync(); };
  }, [api, refresh, sessionId]);
  return {
    rows: rows.filter(row => row.item.session_id === sessionId && row.item.state !== "delivered"),
    error: error?.sessionId === sessionId ? error?.cause : undefined,
    loading: loading !== undefined && loading === sessionId,
    refresh,
  };
}

export function DeliveryListError({ error, refresh, loading }: {
  error: DescribedError;
  refresh: () => Promise<void>;
  loading: boolean;
}) {
  const t = useT();
  return (
    <div className="delivery-status" role="alert">
      <ErrorMessage error={error} />
      <button type="button" className="btn btn-outline btn-sm" disabled={loading}
        onClick={() => void refresh()}>{t("next.queue.reloadDelivery")}</button>
    </div>
  );
}

export function SendAgainButton({ sessionId, attachments, transcriptSeq, disabled, onSend }: {
  sessionId: string;
  attachments: string[];
  transcriptSeq?: number;
  disabled?: boolean;
  onSend: () => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  return <>
    <button type="button" className="btn btn-default btn-sm" disabled={disabled} onClick={() => setOpen(true)}>{t("m33.sendAgain")}</button>
    {open && <MessageConfirmation action={t("m33.sendAgain")} sessionId={sessionId} attachments={attachments}
      transcriptSeq={transcriptSeq} detail={t("m33.resendWarning")}
      disabled={disabled} onClose={close} onConfirm={() => { close(); onSend(); }} />}
  </>;
}

export function DeliveryLabel({ failed, live }: { failed: boolean; live?: boolean }) {
  const t = useT();
  return <span className="delivery-label" data-rejected={failed || undefined} role={live ? "status" : undefined}>
    <Icon name="alert" size={14} />
    {t(failed ? "next.queue.rejected" : "next.queue.uncertain")}
  </span>;
}

export function Delivery({ row, attachments = [], transcriptSeq, blocked, stale, refresh, message, onSettled }: {
  row: DeliveryRow;
  attachments?: string[];
  message?: string;
  transcriptSeq?: number;
  blocked?: boolean;
  stale?: boolean;
  refresh: () => Promise<void>;
  onSettled?: () => void;
}) {
  const api = useApi();
  const t = useT();
  const { item, retry } = row;
  const busy = useQueue(s => Boolean(s.mutating[item.session_id]));
  const sending = useUnsent(s => Boolean(s.sendingBySession[item.session_id]));
  const completed = useRef(false);
  const [handled, setHandled] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState<DescribedError>();
  async function perform(resend: boolean) {
    if (completed.current || stale || (resend && (blocked || retry !== "retry" || useUnsent.getState().sendingBySession[item.session_id]))) return;
    const release = useQueue.getState().beginMutation(item.session_id);
    if (!release) return;
    setConfirm(false);
    setError(undefined);
    try {
      if (resend) await api.deliveryRetry(item.id);
      else await api.deliveryDiscard(item.id);
      completed.current = true;
      setHandled(true);
    } catch (cause) {
      setError(describeError(cause));
    } finally {
      await refresh();
      release();
      onSettled?.();
    }
  }
  if (item.state === "delivered" || handled) return null;
  return (
    <div className="delivery-status queue-row" data-delivery-state={item.state} aria-busy={busy}>
      <div className="queue-summary">
        {message && <span title={message}>{message}</span>}
        <DeliveryLabel failed={item.state === "failed"} live />
      </div>
      <div className="queue-actions">
        <button type="button" className="btn btn-ghost btn-icon-sm" disabled={busy || stale}
          title={t("m33.discard")} aria-label={t("m33.discard")} onClick={() => setConfirm(true)}><Icon name="trash" size={14} /></button>
        {attachments.length > 0 && <span className="queue-attachments" title={attachments.map(baseName).join(", ")}>
          <Icon name="clip" size={14} aria-hidden />{attachments.length}
        </span>}
        {retry === "retry"
          ? <SendAgainButton sessionId={item.session_id} attachments={attachments} transcriptSeq={transcriptSeq}
            disabled={busy || blocked || sending || stale}
            onSend={() => void perform(true)} />
          : <span>{t(retry === "reenter" ? "m33.reenter" : "m33.ended")}</span>}
      </div>
      {confirm && <MessageConfirmation action={t("m33.discard")} sessionId={item.session_id} attachments={attachments}
        transcriptSeq={transcriptSeq} detail={t("next.queue.discardDelivery")} destructive disabled={busy || stale} onClose={() => setConfirm(false)}
        onConfirm={() => void perform(false)} />}
      {error && <div role="alert"><ErrorMessage error={error} /></div>}
    </div>
  );
}
