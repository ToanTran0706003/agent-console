import { create } from "zustand";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";
import { useSessions } from "./sessions";

/** The agent's text while it is still being written: what `assistant-delta` brought, under the id of the message. Never persisted. */
export type Draft = { id: string; text: string };

type TranscriptState = {
  bySession: Record<string, TranscriptItem[]>;
  /** Read boundary captured before sessionOpen marks read, retained until the next open; null when nothing was unseen then. */
  lastSeenOnOpen: Record<string, number | null>;
  /** One draft per session. It goes when the message's final text arrives (see `endsDraft`). */
  drafts: Record<string, Draft | undefined>;
  /**
   * Put what `sessionOpen` returned in place of a session's items. The snapshot is older than the events that came while it was
   * on its way (the core is asked to open, a message is sent, `transcript-appended` beats the answer), so an item newer than
   * the snapshot's last `seq` stays, once.
   */
  load(id: string, items: TranscriptItem[]): void;
  /** Ask the core for the newest transcript page (this also marks the session read) and load its items. */
  fetch(api: Api, id: string): Promise<void>;
  /** Add the item `transcript-appended` announced. A `seq` the session already has is ignored: an event can reach the UI after the open call that already returned its item. */
  append(id: string, item: TranscriptItem): void;
  /** Add what `assistant-delta` said to the session's draft; a delta for another message id starts a new draft. */
  delta(id: string, draftId: string, delta: string): void;
  reset(): void;
};

/**
 * Does this event end the draft? The final text of the same message does: Claude numbers the blocks of message `msg` as
 * `msg:0`, `msg:1`, Codex reuses the id of its deltas for the final text. A turn that ends without its text (stopped,
 * failed, the process exited) leaves nothing to wait for either.
 */
function endsDraft(draft: Draft, event: AgentEvent): boolean {
  switch (event.type) {
    case "assistant_text":
      return event.id === draft.id || event.id.startsWith(`${draft.id}:`);
    case "turn_completed":
    case "error":
    case "exited":
      return true;
    default:
      return false;
  }
}

export const useTranscript = create<TranscriptState>()((set, get) => ({
  bySession: {},
  lastSeenOnOpen: {},
  drafts: {},
  load: (id, items) =>
    set(s => {
      const last = items.reduce((max, item) => Math.max(max, item.seq), -Infinity);
      const newer = (s.bySession[id] ?? []).filter(item => item.seq > last);
      return { bySession: { ...s.bySession, [id]: newer.length ? [...items, ...newer] : items } };
    }),
  fetch: async (api, id) => {
    // On startup the session list may not have arrived yet; read its boundary before opening.
    const session = useSessions.getState().byId[id] ?? (await api.sessionsList()).find(s => s.id === id);
    const seen = session?.last_seen_seq ?? null;
    const { items } = await api.sessionOpen(id);
    // Only what arrived while away is new: nothing unseen at open means no line, even when more arrives while reading.
    const boundary = seen !== null && items.some(item => item.seq > seen) ? seen : null;
    set(s => ({ lastSeenOnOpen: { ...s.lastSeenOnOpen, [id]: boundary } }));
    get().load(id, items);
  },
  append: (id, item) =>
    set(s => {
      const items = s.bySession[id] ?? [];
      const known = items.some(i => i.seq === item.seq);
      const draft = s.drafts[id];
      const ends = draft !== undefined && endsDraft(draft, item.event);
      if (known && !ends) return s;
      return {
        bySession: known ? s.bySession : { ...s.bySession, [id]: [...items, item] },
        drafts: ends ? { ...s.drafts, [id]: undefined } : s.drafts,
      };
    }),
  delta: (id, draftId, delta) =>
    set(s => {
      const draft = s.drafts[id];
      return { drafts: { ...s.drafts, [id]: { id: draftId, text: (draft?.id === draftId ? draft.text : "") + delta } } };
    }),
  reset: () => set({ bySession: {}, drafts: {}, lastSeenOnOpen: {} }),
}));

resetters.push(() => useTranscript.getState().reset());

/** Keep the store in step with the core: `transcript-appended` adds the item to its session. */
export function subscribeTranscript(api: Api): () => void {
  return api.on("transcript-appended", ({ session_id, item }) => useTranscript.getState().append(session_id, item));
}
