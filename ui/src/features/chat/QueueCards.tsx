import { useEffect } from "react";
import type { QueueHold } from "../../bindings/QueueHold";
import type { QueuedMessage } from "../../bindings/QueuedMessage";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useQueue } from "../../state/queue";
import { useSessions } from "../../state/sessions";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { baseName } from "./MessageBubble";
import "./composer.css";

const NONE: QueuedMessage[] = [];

/** The header of a held queue (S-CH-20), by why it waits. */
const HELD: Record<QueueHold, string> = {
  limit: "m31t02b.heldLimit",
  failed: "m31t02b.heldFailed",
  stopped: "m31t07.heldStopped",
};

/** What a queued message shows: its text, or the names of its files when it has none. */
const preview = (m: QueuedMessage) => (m.text !== "" ? m.text : m.attachments.map(baseName).join(", "));

/**
 * The messages that wait for the running turn to end (S-CH-6), as dashed cards above the box: send one now into the
 * turn, take it back to edit it, delete it, or clear them all. Every command answers with the queue as it is, which
 * replaces what the store has. Nothing shows while the queue is empty. A held queue (S-CH-20: the last turn hit a usage
 * limit or failed, or the user pressed Stop) says why in its header and offers Resume, which sends the first message
 * now.
 */
export function QueueCards(props: { sessionId: string; onEdit: (text: string, attachments: string[]) => void }) {
  const { sessionId: id, onEdit } = props;
  const t = useT();
  const api = useApi();
  const items = useQueue(s => s.bySession[id]) ?? NONE;
  const hold = useSessions(s => s.byId[id]?.queue_hold);

  // a queue outlives the app: what waits from before a restart is on the core's side
  useEffect(() => {
    useQueue
      .getState()
      .load(api, id)
      .catch(e => flash(describeError(e)));
  }, [api, id]);

  if (items.length === 0) return null;
  const apply = (call: Promise<QueuedMessage[]>) => call.then(list => useQueue.getState().set(id, list), e => flash(describeError(e)));
  const edit = (m: QueuedMessage) =>
    api.sessionQueueRemove(id, m.id).then(
      list => {
        useQueue.getState().set(id, list);
        onEdit(m.text, m.attachments);
      },
      e => flash(describeError(e)),
    );

  return (
    <div className="qcards">
      <div className="qch">
        <span>
          <Icon name={hold ? "pause" : "clock"} size={14} />
          {t(hold ? HELD[hold] : "queue.header", { n: items.length })}
        </span>
        <button type="button" className="btn btn-ghost btn-xs qlink" onClick={() => void apply(api.sessionQueueClear(id))}>
          {t("queue.clear")}
        </button>
        {hold ? <Tooltip content={t("m31t02b.resumeTip")}><button type="button" className="btn btn-default btn-xs" onClick={() => void apply(api.sessionQueueResume(id))}>
          <Icon name="play" size={12} />
          {t("m31t02b.resume")}
        </button></Tooltip> : null}
      </div>
      {items.map(m => (
        <div className="qc" key={m.id}>
          <Tooltip content={preview(m)}><span className="qt">
            {preview(m)}
          </span></Tooltip>
          <button type="button" className="btn btn-ghost btn-xs qb" onClick={() => void apply(api.sessionQueueSendNow(id, m.id))}>
            {t("queue.steer")}
          </button>
          <button type="button" className="btn btn-ghost btn-xs qb" onClick={() => void edit(m)}>
            {t("queue.edit")}
          </button>
          <Tooltip content={t("queue.delete")}><button type="button" className="btn btn-ghost btn-icon-xs qb" aria-label={t("queue.delete")} onClick={() => void apply(api.sessionQueueRemove(id, m.id))}>
            <Icon name="x" size={14} />
          </button></Tooltip>
        </div>
      ))}
    </div>
  );
}
