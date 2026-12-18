import { useCallback, useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import { baseName } from "../features/chat/MessageBubble";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useQueue } from "../state/queue";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
import { onWindowResync } from "../state/wire";
import { ErrorMessage } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { Delivery, DeliveryListError, type useDeliveries } from "./Delivery";
import { MessageConfirmation } from "./MessageConfirmation";

type Confirmation = { kind: "remove"; item: QueuedMessage } | { kind: "clear"; items: QueuedMessage[] };
const preview = (item: QueuedMessage) => item.text || item.attachments.map(baseName).join(", ");
const selectionChanged = (selection: Confirmation, list: QueuedMessage[] | undefined) => selection.kind === "clear"
  ? list?.length !== selection.items.length || selection.items.some((item, index) => list[index]?.id !== item.id)
  : !list?.some(item => item.id === selection.item.id);

export function Queue({ sessionId: id, onEdit, composer, deliveries, pending, uncertainty, sendBlocked }: {
  sessionId: string;
  onEdit: (text: string, files: string[]) => void;
  composer: RefObject<HTMLTextAreaElement | null>;
  deliveries?: ReturnType<typeof useDeliveries>;
  pending?: ReactNode;
  uncertainty?: ReactNode;
  sendBlocked?: boolean;
}) {
  const api = useApi();
  const t = useT();
  const items = useQueue(s => s.bySession[id]);
  const busy = useQueue(s => Boolean(s.mutating[id]));
  const queueHold = useSessions(s => s.byId[id]?.queue_hold);
  const hold = items?.length ? queueHold : undefined;
  const transcript = useTranscript(s => deliveries?.rows.length ? s.bySession[id] : undefined);
  const panel = useRef<HTMLElement>(null);
  const listId = useId();
  const [collapsed, setCollapsed] = useState(false);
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

  const focusAfterAction = () => {
    const target = composer.current;
    if (!target?.isConnected || target.dataset.queueSession !== id) return;
    const active = target.ownerDocument.activeElement;
    if (active === target.ownerDocument.body || panel.current?.contains(active)) target.focus();
  };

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
      focusAfterAction();
    }
  }

  const close = () => setConfirm(undefined);
  const confirmAction = () => {
    if (!confirm || selectionChanged(confirm, useQueue.getState().bySession[id])) return;
    if (confirm.kind === "clear" && !useSessions.getState().byId[id]?.queue_hold) return;
    close();
    if (confirm.kind === "clear") void mutate(() => api.sessionQueueClear(id));
    else void mutate(() => api.sessionQueueRemove(id, confirm.item.id));
  };
  const actOnItem = (item: QueuedMessage, edit: boolean) => {
    if (!useQueue.getState().bySession[id]?.some(row => row.id === item.id)) return;
    if (!edit && (sendBlocked || useSessions.getState().byId[id]?.state === "disconnected")) return;
    void mutate(() => edit ? api.sessionQueueRemove(id, item.id) : api.sessionQueueSendNow(id, item.id), edit ? item : undefined);
  };
  const changed = confirm && (selectionChanged(confirm, items) || (confirm.kind === "clear" && !hold));
  const count = (items?.length ?? 0) + (deliveries?.rows.length ?? 0) + Number(Boolean(pending || uncertainty));
  const heading = items?.length || pending ? "next.queue.queued" : "next.queue.recovery";
  const label = hold ? t("next.queue.paused") : collapsed ? t("next.queue.count", { n: count }) : t(heading);
  if (!count && collapsed) setCollapsed(false);
  if (!count && !error && !deliveries?.error && !loading && !confirm) return null;
  return (
    <section ref={panel} className="queue-panel" aria-label={t("next.queue.title")} aria-busy={busy}>
      {count ? <>
        <div className="queue-header">
          <button type="button" className="btn btn-ghost btn-sm queue-fold" aria-expanded={!collapsed} aria-controls={listId}
            onClick={() => setCollapsed(value => !value)}>
            <span className={hold ? "queue-paused" : undefined}>{label}</span>
            <Icon name={collapsed ? "chevd" : "chevron-up"} size={12} />
            {hold && collapsed && <span>{t("next.queue.count", { n: count })}</span>}
          </button>
          {hold && items && <div className="queue-actions">
              <button type="button" className="btn btn-ghost btn-sm" disabled={busy}
                onClick={() => setConfirm({ kind: "clear", items })}><Icon name="trash" size={14} />{t("next.queue.clear")}</button>
              <button type="button" className="btn btn-default btn-sm" disabled={busy || sendBlocked} title={t("next.queue.resumeTip")}
                onClick={() => {
                  if (sendBlocked || useSessions.getState().byId[id]?.state === "disconnected" || !useSessions.getState().byId[id]?.queue_hold || !useQueue.getState().bySession[id]?.length) return;
                  void mutate(() => api.sessionQueueResume(id));
                }}><Icon name="play" size={14} />{t("next.queue.resume")}</button>
          </div>}
        </div>
        {hold && <div className="queue-hold" role="status">{t(`next.queue.${hold === "limit" ? "quota" : hold}`)}</div>}
        <ul className="queue-list" id={listId} hidden={collapsed}>
          {(pending || uncertainty) && <li>{pending}{uncertainty}</li>}
          {items?.map(item => <QueueRow key={item.id} item={item} busy={busy} sendBlocked={sendBlocked} onEdit={() => actOnItem(item, true)}
            onRemove={() => setConfirm({ kind: "remove", item })} onSend={() => actOnItem(item, false)} />)}
          {deliveries?.rows.map(row => {
            const event = transcript?.find(item => item.seq === row.seq)?.event;
            const message = event?.type === "user_message" ? event : undefined;
            return <li key={row.item.id}>
              <Delivery row={row} refresh={deliveries.refresh} stale={deliveries.loading || Boolean(deliveries.error)} blocked={sendBlocked}
                message={message?.text} attachments={message?.attachments} onSettled={focusAfterAction}
                transcriptSeq={message || row.item.request_id ? undefined : row.seq} />
            </li>;
          })}
        </ul>
      </> : loading && !items ? <div className="queue-hold" role="status">{t("next.queue.loading")}</div> : null}
      {deliveries?.error && <DeliveryListError error={deliveries.error} refresh={deliveries.refresh} loading={deliveries.loading} />}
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

function QueueRow({ item, busy, sendBlocked, onEdit, onRemove, onSend }: {
  item: QueuedMessage;
  busy: boolean;
  sendBlocked?: boolean;
  onEdit: () => void;
  onRemove: () => void;
  onSend: () => void;
}) {
  const t = useT();
  const line = useRef<HTMLSpanElement>(null);
  const textId = useId();
  const [clipped, setClipped] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const text = preview(item);
  useEffect(() => {
    const element = line.current!;
    const measure = () => setClipped(element.scrollWidth > element.clientWidth);
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    measure();
    return () => observer.disconnect();
  }, [text, expanded]);
  return <li className="queue-row">
    <div className="queue-summary"><span ref={line} id={textId} data-expanded={expanded || undefined} title={text}>{text}</span></div>
    <div className="queue-actions">
      <div className="queue-row-tools">
        <button type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={onEdit}>{t("queue.edit")}</button>
        <button type="button" className="btn btn-ghost btn-icon-sm" disabled={busy} aria-label={t("next.queue.remove")}
          title={t("next.queue.remove")} onClick={onRemove}><Icon name="trash" size={14} /></button>
      </div>
      {item.attachments.length > 0 && <span className="queue-attachments" title={item.attachments.map(baseName).join(", ")}>
        <Icon name="clip" size={14} aria-hidden />{item.attachments.length}
      </span>}
      {(clipped || expanded) && <button type="button" className="btn btn-ghost btn-icon-sm"
        aria-label={t(expanded ? "next.queue.collapseMessage" : "next.queue.expandMessage")}
        aria-expanded={expanded} aria-controls={textId} onClick={() => setExpanded(value => !value)}>
        <Icon name={expanded ? "chevron-up" : "chevd"} size={12} />
      </button>}
      <button type="button" className="btn btn-ghost btn-sm" disabled={busy || sendBlocked} onClick={onSend}>
        <Icon name="send" size={14} />{t("next.queue.sendNow")}
      </button>
    </div>
  </li>;
}
