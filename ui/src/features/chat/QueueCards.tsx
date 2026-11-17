import { useEffect } from "react";
import type { QueuedMessage } from "../../bindings/QueuedMessage";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useQueue } from "../../state/queue";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { baseName } from "./MessageBubble";
import "./composer.css";

const NONE: QueuedMessage[] = [];

/** What a queued message shows: its text, or the names of its files when it has none. */
const preview = (m: QueuedMessage) => (m.text !== "" ? m.text : m.attachments.map(baseName).join(", "));

/**
 * The messages that wait for the running turn to end (S-CH-6), as dashed cards above the box: send one now into the
 * turn, take it back to edit it, delete it, or clear them all. Every command answers with the queue as it is, which
 * replaces what the store has. Nothing shows while the queue is empty.
 */
export function QueueCards(props: { sessionId: string; onEdit: (text: string, attachments: string[]) => void }) {
  const { sessionId: id, onEdit } = props;
  const t = useT();
  const api = useApi();
  const items = useQueue(s => s.bySession[id]) ?? NONE;

  // a queue outlives the app: what waits from before a restart is on the core's side
  useEffect(() => {
    useQueue
      .getState()
      .load(api, id)
      .catch(e => flash(errorText(e)));
  }, [api, id]);

  if (items.length === 0) return null;
  const apply = (call: Promise<QueuedMessage[]>) => call.then(list => useQueue.getState().set(id, list), e => flash(errorText(e)));
  const edit = (m: QueuedMessage) =>
    api.sessionQueueRemove(id, m.id).then(
      list => {
        useQueue.getState().set(id, list);
        onEdit(m.text, m.attachments);
      },
      e => flash(errorText(e)),
    );

  return (
    <div className="qcards">
      <div className="qch">
        <span>
          <Icon name="clock" size={14} />
          {t("queue.header", { n: items.length })}
        </span>
        <button type="button" className="qlink" onClick={() => void apply(api.sessionQueueClear(id))}>
          {t("queue.clear")}
        </button>
      </div>
      {items.map(m => (
        <div className="qc" key={m.id}>
          <span className="qt" title={preview(m)}>
            {preview(m)}
          </span>
          <button type="button" className="qb" onClick={() => void apply(api.sessionQueueSendNow(id, m.id))}>
            {t("queue.steer")}
          </button>
          <button type="button" className="qb" onClick={() => void edit(m)}>
            {t("queue.edit")}
          </button>
          <button type="button" className="qb" aria-label={t("queue.delete")} onClick={() => void apply(api.sessionQueueRemove(id, m.id))}>
            <Icon name="x" size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
