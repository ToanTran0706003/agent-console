import type { Api } from "../../ipc/api";
import type { SendOutcome } from "../../bindings/SendOutcome";
import { DeadlineError, withDeadline } from "../../ipc/deadline";
import { describeError } from "../../ipc/errorText";
import { signInAgainFor } from "../../state/accounts";
import { useQueue } from "../../state/queue";
import { useSessions } from "../../state/sessions";
import { useUnsent, type Unsent } from "../../state/unsent";
import { flash } from "../../ui/flash";

export const SENDING_LABEL_AFTER_MS = 300;
export const SEND_DEADLINE_MS = 30_000;

// An old rejection must not put the draft back while a newer retry is still pending.
const attempts = new WeakMap<Unsent, object>();

export async function deliver(api: Api, sessionId: string): Promise<void> {
  const sending = useUnsent.getState().sendingBySession[sessionId];
  if (!sending) return;
  const { draft, steer, clientId } = sending;
  const queueAtSend = useQueue.getState().bySession[sessionId];
  const attempt = {};
  attempts.set(draft, attempt);
  const owns = () => useUnsent.getState().sendingBySession[sessionId]?.clientId === clientId;
  const settle = (outcome: SendOutcome) => {
    if (!owns() || !useUnsent.getState().finishSend(sessionId, draft)) return;
    // The durable attempt now owns the payload. DeliveryStatus follows its writer receipt.
    if (outcome.type === "attempted") return;
    if (outcome.type === "queued") {
      const store = useQueue.getState();
      const queue = store.bySession[sessionId];
      if (queue?.some(m => m.id === outcome.queued.id)) return;
      // An intervening queue event may already have removed the message.
      if (queue === queueAtSend) store.set(sessionId, [...(queue ?? []), outcome.queued]);
      else void store.load(api, sessionId).catch(() => {});
    }
  };
  const failed = (error: unknown) => {
    if (!owns() || attempts.get(draft) !== attempt) return;
    const now = useUnsent.getState().bySession[sessionId];
    if (useUnsent.getState().finishSend(sessionId, draft, {
      text: now?.text ? `${draft.text}\n${now.text}` : draft.text,
      attachments: [...new Set([...draft.attachments, ...(now?.attachments ?? [])])],
    })) {
      // S-AC-17: a send refused for a signed-out account offers its Sign in again
      const said = describeError(error);
      flash(said, signInAgainFor(said, useSessions.getState().byId[sessionId]?.agent));
    }
  };
  let answer: Promise<SendOutcome> | undefined;
  try {
    answer = api.sessionSend(sessionId, draft.text.trim(), draft.attachments, steer, clientId);
    settle(await withDeadline(answer, SEND_DEADLINE_MS, "sessionSend"));
  } catch (error) {
    if (error instanceof DeadlineError && answer) {
      if (owns() && attempts.get(draft) === attempt) useUnsent.getState().markUncertain(sessionId, draft);
      void answer.then(settle, failed);
    } else failed(error);
  }
}
