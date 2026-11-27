import { create } from "zustand";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";
import { useSessions } from "./sessions";
import { useUi } from "./ui";

/** The agent's text while it is still being written: what `assistant-delta` brought, under the id of the message. Never persisted. */
export type Draft = { id: string; text: string };
const KEEP_TRANSCRIPTS = 3;
export const OPEN_ITEMS_CAP = 2_000;

function trimItems(items: TranscriptItem[]): TranscriptItem[] {
  if (items.length <= OPEN_ITEMS_CAP + 200) return items;
  const open = new Map<string, number>();
  for (let index = 0; index < items.length; index++) {
    const event = items[index]!.event;
    if (event.type === "permission_requested") open.set(`permission:${event.request_id}`, index);
    else if (event.type === "question_asked") open.set(`question:${event.request_id}`, index);
    else if (event.type === "permission_resolved") open.delete(`permission:${event.request_id}`);
    else if (event.type === "question_resolved") open.delete(`question:${event.request_id}`);
  }
  let cut = items.length - OPEN_ITEMS_CAP;
  for (const index of open.values()) cut = Math.min(cut, index);
  return cut ? items.slice(cut) : items;
}

type TranscriptState = {
  bySession: Record<string, TranscriptItem[]>;
  /** A history lineage only changes when rows can change anywhere other than the end. */
  lineage: Record<string, object>;
  status: Record<string, { kind: "loading" | "loaded" } | { kind: "error"; error: unknown }>;
  hasMore: Record<string, boolean>;
  fetchEarlier(api: Api, id: string): Promise<boolean>;
  retain(id: string): () => void;
  trim(id: string): boolean;
  forget(id: string): void;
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
  /**
   * S-RS-1: read the newest page again after events were dropped, marking nothing read, and merge it as `fetch` does.
   * A draft whose final text is in a row the store did not have ends. Nothing happens for a session the store does not hold.
   */
  reread(api: Api, id: string): Promise<void>;
  /** Add the item `transcript-appended` announced. A `seq` the session already has is ignored: an event can reach the UI after the open call that already returned its item. */
  append(id: string, item: TranscriptItem, clearDraft?: boolean): void;
  /** Add what `assistant-delta` said to the session's draft; a delta for another message id starts a new draft. */
  delta(id: string, draftId: string, delta: string): void;
  publishDrafts(drafts: Record<string, Draft>): void;
  reset(): void;
};

/**
 * Does this event end the draft? The final text of the same message does: Claude numbers the blocks of message `msg` as
 * `msg:0`, `msg:1`, Codex reuses the id of its deltas for the final text. A turn that ends without its text (stopped,
 * failed, the process exited) leaves nothing to wait for either.
 */
export function endsDraft(draftId: string, event: AgentEvent): boolean {
  switch (event.type) {
    case "assistant_text":
      return event.id === draftId || event.id.startsWith(`${draftId}:`);
    case "turn_completed":
    case "error":
    case "exited":
      return true;
    default:
      return false;
  }
}

export const useTranscript = create<TranscriptState>()((set, get) => {
  let recent: string[] = [];
  const held = new Map<string, { count: number }>();
  const opening = new Map<string, object>();
  const paging = new Map<string, { request: Promise<boolean>; supersede(): void }>();
  const cancelEarlier = (id: string) => {
    paging.get(id)?.supersede();
    paging.delete(id);
  };
  const retained = (id: string) => {
    const current = useUi.getState().currentSessionId;
    if (id === current || held.has(id)) return true;
    const index = recent.indexOf(id);
    return index >= 0 && (index < KEEP_TRANSCRIPTS || !current || recent.includes(current));
  };
  const tracked = (id: string, state: TranscriptState) => retained(id) || Object.hasOwn(state.bySession, id);
  const drop = (dropped: string[]) => set(state => {
    if (!dropped.length) return state;
    const bySession = { ...state.bySession }, lineage = { ...state.lineage }, status = { ...state.status };
    const hasMore = { ...state.hasMore }, lastSeenOnOpen = { ...state.lastSeenOnOpen };
    for (const id of dropped) {
      delete bySession[id];
      delete lineage[id];
      delete status[id];
      delete hasMore[id];
      delete lastSeenOnOpen[id];
      cancelEarlier(id);
      opening.delete(id);
    }
    return { bySession, lineage, status, hasMore, lastSeenOnOpen };
  });
  const evict = () => drop([...new Set([...Object.keys(get().bySession), ...Object.keys(get().status)])]
    .filter(id => !retained(id)));
  return {
    bySession: {},
    lineage: {},
    status: {},
    hasMore: {},
    trim: id => {
      const items = get().bySession[id];
      if (!items) return false;
      const kept = trimItems(items);
      if (kept === items) return false;
      cancelEarlier(id);
      set(s => ({ bySession: { ...s.bySession, [id]: kept }, lineage: { ...s.lineage, [id]: {} }, hasMore: { ...s.hasMore, [id]: true } }));
      return true;
    },
    forget: id => {
      recent = recent.filter(other => other !== id);
      held.delete(id);
      drop([id]);
      set(state => {
        const drafts = { ...state.drafts };
        delete drafts[id];
        return { drafts };
      });
    },
    fetchEarlier: (api, id) => {
      const pending = paging.get(id);
      if (pending) return pending.request;
      const first = get().bySession[id]?.[0];
      if (!get().hasMore[id] || !first) return Promise.resolve(false);
      let supersede!: () => void;
      const superseded = new Promise<boolean>(resolve => { supersede = () => resolve(false); });
      const page = api.sessionTranscriptPage(id, first.seq).then(({ items, has_more }) => {
        const current = get().bySession[id];
        if (paging.get(id)?.request !== request || current?.[0] !== first) return false;
        set(state => ({
          bySession: { ...state.bySession, [id]: [...items, ...current] },
          lineage: { ...state.lineage, [id]: {} },
          hasMore: { ...state.hasMore, [id]: has_more },
        }));
        return true;
      });
      const request = Promise.race([page, superseded]).finally(() => {
        if (paging.get(id)?.request === request) paging.delete(id);
      });
      paging.set(id, { request, supersede });
      return request;
    },
    retain: id => {
      const pin = held.get(id) ?? { count: 0 };
      held.set(id, pin);
      pin.count++;
      let active = true;
      return () => {
        if (!active || held.get(id) !== pin) return;
        active = false;
        if (--pin.count === 0) held.delete(id);
        evict();
      };
    },
    lastSeenOnOpen: {},
    drafts: {},
    load: (id, items) =>
      set(s => ({
        bySession: { ...s.bySession, [id]: mergeSnapshot(s.bySession[id], items) },
        lineage: { ...s.lineage, [id]: {} },
        status: { ...s.status, [id]: { kind: "loaded" } },
      })),
    fetch: async (api, id) => {
      const token = {};
      cancelEarlier(id);
      opening.set(id, token);
      recent = [id, ...recent.filter(other => other !== id)].slice(0, KEEP_TRANSCRIPTS + 1);
      set(s => ({ status: { ...s.status, [id]: { kind: "loading" } } }));
      evict();
      try {
        // On startup the session list may not have arrived yet; read its boundary before opening.
        const session = useSessions.getState().byId[id] ?? (await api.sessionsList()).find(s => s.id === id);
        const seen = session?.last_seen_seq ?? null;
        const { items, has_more } = await api.sessionOpen(id);
        if (opening.get(id) !== token || !retained(id)) return;
        cancelEarlier(id);
        set(s => {
          const { loaded, hasMore } = mergePage(s.bySession[id], items, has_more, s.hasMore[id]);
          const boundary = seen !== null && loaded.some(item => item.seq > seen) ? seen : null;
          return {
            bySession: { ...s.bySession, [id]: loaded },
            lineage: { ...s.lineage, [id]: {} },
            status: { ...s.status, [id]: { kind: "loaded" } },
            lastSeenOnOpen: { ...s.lastSeenOnOpen, [id]: boundary },
            hasMore: { ...s.hasMore, [id]: hasMore },
          };
        });
      } catch (error) {
        if (opening.get(id) === token) set(s => ({ status: { ...s.status, [id]: { kind: "error", error } } }));
        throw error;
      } finally {
        if (opening.get(id) === token) opening.delete(id);
      }
    },
    reread: async (api, id) => {
      const { items, has_more } = await api.sessionTranscriptPage(id, null);
      set(s => {
        const current = s.bySession[id];
        if (!current) return s;
        const { loaded, hasMore } = mergePage(current, items, has_more, s.hasMore[id]);
        // Only a row the store did not have can end the draft: the rows it had came as events and did not.
        const last = current.at(-1)?.seq ?? -Infinity;
        const draft = s.drafts[id];
        const ended = draft !== undefined && items.some(item => item.seq > last && endsDraft(draft.id, item.event));
        const drafts = ended ? { ...s.drafts } : s.drafts;
        if (ended) delete drafts[id];
        return {
          bySession: { ...s.bySession, [id]: loaded },
          lineage: { ...s.lineage, [id]: {} },
          hasMore: { ...s.hasMore, [id]: hasMore },
          drafts,
        };
      });
    },
    append: (id, item, clearDraft) =>
      set(s => {
        const draft = s.drafts[id];
        const ends = draft !== undefined && (clearDraft || endsDraft(draft.id, item.event));
        const drafts = ends ? { ...s.drafts } : s.drafts;
        if (ends) delete drafts[id];
        if (!tracked(id, s)) return ends ? { drafts } : s;
        const items = s.bySession[id] ?? [];
        let index = items.length;
        if (item.seq <= (items.at(-1)?.seq ?? -Infinity)) {
          let low = 0;
          while (low < index) {
            const middle = (low + index) >>> 1;
            if (items[middle]!.seq < item.seq) low = middle + 1;
            else index = middle;
          }
        }
        const known = items[index]?.seq === item.seq || (s.hasMore[id] && item.seq < (items[0]?.seq ?? -Infinity));
        if (known && !ends) return s;
        const added = known ? items : index === items.length ? [...items, item] : [...items.slice(0, index), item, ...items.slice(index)];
        const kept = known || held.has(id) ? added : trimItems(added);
        const trimmed = kept !== added;
        return {
          bySession: known ? s.bySession : {
            ...s.bySession,
            [id]: kept,
          },
          lineage: !trimmed && (known || (index === items.length && s.lineage[id])) ? s.lineage : { ...s.lineage, [id]: {} },
          hasMore: trimmed ? { ...s.hasMore, [id]: true } : s.hasMore,
          drafts,
        };
      }),
    delta: (id, draftId, delta) =>
      set(s => {
        const draft = s.drafts[id];
        return { drafts: { ...s.drafts, [id]: { id: draftId, text: (draft?.id === draftId ? draft.text : "") + delta } } };
      }),
    publishDrafts: drafts => set(s => ({ drafts: { ...s.drafts, ...drafts } })),
    reset: () => {
      recent = [];
      held.clear();
      opening.clear();
      for (const id of paging.keys()) cancelEarlier(id);
      set({ bySession: {}, lineage: {}, status: {}, drafts: {}, lastSeenOnOpen: {}, hasMore: {} });
    },
  };
});

/**
 * The newest page merged into what the store holds (`fetch`, `reread`): the rows older than the page stay when it overlaps
 * them, so paging back is not lost, and rows newer than the page stay once.
 */
function mergePage(current: TranscriptItem[] | undefined, items: TranscriptItem[], pageHasMore: boolean, hadMore: boolean | undefined) {
  const first = items[0]?.seq ?? Infinity;
  const overlaps = current && current[0] && current[0].seq <= first && current.some(item => item.seq === first);
  const older = overlaps ? current.filter(item => item.seq < first) : [];
  return {
    loaded: mergeSnapshot(current, older.length ? [...older, ...items] : items),
    hasMore: overlaps ? pageHasMore && (hadMore ?? true) : pageHasMore,
  };
}

function mergeSnapshot(current: TranscriptItem[] | undefined, items: TranscriptItem[]): TranscriptItem[] {
  const last = items.at(-1)?.seq ?? -Infinity;
  const newer = current?.filter(item => item.seq > last);
  return newer?.length ? [...items, ...newer] : items;
}

resetters.push(() => useTranscript.getState().reset());

/** Keep the store in step with the core: `transcript-appended` adds the item to its session. */
export function subscribeTranscript(api: Api): () => void {
  return api.on("transcript-appended", ({ session_id, item }) => useTranscript.getState().append(session_id, item));
}
