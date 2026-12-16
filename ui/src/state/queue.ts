import { create } from "zustand";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type QueueState = {
  /** The messages waiting for each session's turn to end, oldest first. */
  bySession: Record<string, QueuedMessage[] | undefined>;
  mutating: Record<string, object | undefined>;
  /** Replace a session's queue: what `queue-changed` or a queue command said it is now. */
  set(sessionId: string, items: QueuedMessage[]): void;
  load(api: Api, sessionId: string): Promise<void>;
  apply(sessionId: string, mutate: () => Promise<QueuedMessage[]>): Promise<void>;
  beginMutation(sessionId: string): (() => void) | undefined;
  reset(): void;
};

export const useQueue = create<QueueState>()((set, get) => {
  const reads = new Map<string, object>();
  const writes = new Map<string, object>();
  const show = (id: string, items: QueuedMessage[]) => set(s => ({ bySession: { ...s.bySession, [id]: items } }));
  return {
    bySession: {},
    mutating: {},
    set(id, items) {
      reads.delete(id);
      writes.set(id, {});
      show(id, items);
    },
    async load(api, id) {
      const read = {};
      reads.set(id, read);
      try {
        const items = await api.sessionQueueList(id);
        if (reads.get(id) === read) show(id, items);
      } catch (error) {
        if (reads.get(id) === read) throw error;
      } finally {
        if (reads.get(id) === read) reads.delete(id);
      }
    },
    async apply(id, mutate) {
      const write = {};
      writes.set(id, write);
      const items = await mutate();
      if (writes.get(id) === write) get().set(id, items);
    },
    beginMutation(id) {
      if (get().mutating[id]) return;
      const token = {};
      set(s => ({ mutating: { ...s.mutating, [id]: token } }));
      return () => set(s => {
        if (s.mutating[id] !== token) return s;
        const mutating = { ...s.mutating };
        delete mutating[id];
        return { mutating };
      });
    },
    reset() {
      reads.clear();
      writes.clear();
      set({ bySession: {}, mutating: {} });
    },
  };
});

resetters.push(() => useQueue.getState().reset());
