import { create } from "zustand";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type TranscriptState = {
  bySession: Record<string, TranscriptItem[]>;
  /** Replace a session's items: what `sessionOpen` returned. */
  load(id: string, items: TranscriptItem[]): void;
  /** Ask the core for the session's transcript (this also marks the session read) and `load` it. */
  fetch(api: Api, id: string): Promise<void>;
  /** Add the item `transcript-appended` announced. A `seq` the session already has is ignored: an event can reach the UI after the open call that already returned its item. */
  append(id: string, item: TranscriptItem): void;
  reset(): void;
};

export const useTranscript = create<TranscriptState>()((set, get) => ({
  bySession: {},
  load: (id, items) => set(s => ({ bySession: { ...s.bySession, [id]: items } })),
  fetch: async (api, id) => get().load(id, await api.sessionOpen(id)),
  append: (id, item) =>
    set(s => {
      const items = s.bySession[id] ?? [];
      return items.some(i => i.seq === item.seq) ? s : { bySession: { ...s.bySession, [id]: [...items, item] } };
    }),
  reset: () => set({ bySession: {} }),
}));

resetters.push(() => useTranscript.getState().reset());

/** Keep the store in step with the core: `transcript-appended` adds the item to its session. */
export function subscribeTranscript(api: Api): () => void {
  return api.on("transcript-appended", ({ session_id, item }) => useTranscript.getState().append(session_id, item));
}
