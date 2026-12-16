import { useCallback, useEffect, useRef, useState } from "react";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import { baseName } from "../features/chat/MessageBubble";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useQueue } from "../state/queue";
import { useSessions } from "../state/sessions";
import { onWindowResync } from "../state/wire";
import { ErrorMessage } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { MessageConfirmation } from "./MessageConfirmation";

type Confirmation = { kind: "remove"; item: QueuedMessage } | { kind: "clear"; items: QueuedMessage[] };
const preview = (item: QueuedMessage) => item.text || item.attachments.map(baseName).join(", ");
const selectionChanged = (selection: Confirmation, list: QueuedMessage[] | undefined) => selection.kind === "clear"
  ? list?.length !== selection.items.length || selection.items.some((item, index) => list[index]?.id !== item.id)
  : !list?.some(item => item.id === selection.item.id);

export function Queue({ sessionId: id, onEdit }: { sessionId: string; onEdit: (text: string, files: string[]) => void }) {
  const api = useApi();
  const t = useT();
  const items = useQueue(s => s.bySession[id]);
  const busy = useQueue(s => Boolean(s.mutating[id]));
  const hold = useSessions(s => s.byId[id]?.queue_hold);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<DescribedError>();
  const [confirm, setConfirm] = useState<Confirmation>();
  const revision = useRef(0);
  const load = useCallback(async () => {
    const current = ++revision.current;
    setLoading(true);
    setError(undefined);
    try {
      await useQueue.getState().load(api, id);
    } catch (cause) {
      if (revision.current === current) setError(describeError(cause));
    } finally {
      if (revision.current === current) setLoading(false);
    }
  }, [api, id]);
  useEffect(() => {
    const off = onWindowResync(api, () => void load());
    void load();
    return () => { revision.current++; off(); };
  }, [api, load]);

  async function mutate(operation: () => Promise<QueuedMessage[]>, item?: QueuedMessage) {
    const store = useQueue.getState();
    const release = store.beginMutation(id);
    if (!release) return;
    setError(undefined);
    try {
      await store.apply(id, operation);
      if (item) onEdit(item.text, item.attachments);
    } catch (cause) {
      setError(describeError(cause));
      await store.load(api, id).catch(() => {});
    } finally {
      release();
    }
  }

  const close = () => setConfirm(undefined);
  const confirmAction = () => {
    if (!confirm || selectionChanged(confirm, useQueue.getState().bySession[id])) return;
    close();
    if (confirm.kind === "clear") void mutate(() => api.sessionQueueClear(id));
    else void mutate(() => api.sessionQueueRemove(id, confirm.item.id));
  };
  const actOnItem = (item: QueuedMessage, edit: boolean) => {
    if (!useQueue.getState().bySession[id]?.some(row => row.id === item.id)) return;
    void mutate(() => edit ? api.sessionQueueRemove(id, item.id) : api.sessionQueueSendNow(id, item.id), edit ? item : undefined);
  };
  const changed = confirm && selectionChanged(confirm, items);
  if (!items?.length && !error && !loading && !confirm) return null;
  return (
    <section className="queue-panel" aria-label={t("next.queue.title")} aria-busy={busy || loading}>
      {items?.length ? <>
        <div className="queue-header">
          <div className="queue-line" role="status">
            <Icon name={hold ? "pause" : "clock"} size={14} />
            {hold ? <>
              <span className="queue-paused">{t("next.queue.paused")}</span>
              <span>{t(`next.queue.${hold === "limit" ? "quota" : hold}`)}</span>
              <span>{t("next.queue.count", { n: items.length })}</span>
            </> : <span>{t("queue.header", { n: items.length })}</span>}
          </div>
          <div className="queue-actions">
            <button type="button" className="btn btn-ghost btn-sm" disabled={busy}
              onClick={() => setConfirm({ kind: "clear", items })}>{t("next.queue.clear")}</button>
            {hold && <button type="button" className="btn btn-default btn-sm" disabled={busy}
              onClick={() => {
                if (!useSessions.getState().byId[id]?.queue_hold || !useQueue.getState().bySession[id]?.length) return;
                void mutate(() => api.sessionQueueResume(id));
              }}>{t("next.queue.resume")}</button>}
          </div>
        </div>
        <ul className="queue-list">
          {items.map(item => <li className="queue-row" key={item.id}>
            <div className="queue-summary">
              <span title={preview(item)}>{preview(item)}</span>
              {item.text && item.attachments.length > 0 && <span title={item.attachments.map(baseName).join(", ")}>
                {item.attachments.map(baseName).join(", ")}
              </span>}
            </div>
            <div className="queue-actions">
              <button type="button" className="btn btn-ghost btn-sm" disabled={busy}
                onClick={() => actOnItem(item, false)}>{t("next.queue.sendNow")}</button>
              <button type="button" className="btn btn-ghost btn-sm" disabled={busy}
                onClick={() => actOnItem(item, true)}>{t("queue.edit")}</button>
              <button type="button" className="btn btn-ghost btn-icon-sm" disabled={busy} aria-label={t("next.queue.remove")}
                title={t("next.queue.remove")} onClick={() => setConfirm({ kind: "remove", item })}><Icon name="x" size={14} /></button>
            </div>
          </li>)}
        </ul>
      </> : loading && !items ? <div role="status">{t("next.queue.loading")}</div> : null}
      {error && <div className="queue-line" role="alert">
        <ErrorMessage error={error} />
        <button type="button" className="btn btn-outline btn-sm" disabled={busy || loading}
          onClick={() => void load()}>{t("next.queue.reload")}</button>
      </div>}
      {confirm && <MessageConfirmation action={t(confirm.kind === "remove" ? "next.queue.remove" : "next.queue.clear")} sessionId={id}
        attachments={confirm.kind === "remove" ? confirm.item.attachments : [...new Set(confirm.items.flatMap(item => item.attachments))]}
        message={confirm.kind === "remove" ? preview(confirm.item) : undefined}
        detail={changed ? t("next.queue.changed") : confirm.kind === "remove" ? t("next.queue.removeMessage")
          : t("next.queue.clearMessages", { n: confirm.items.length })}
        destructive disabled={busy || changed} onClose={close} onConfirm={confirmAction} />}
    </section>
  );
}
