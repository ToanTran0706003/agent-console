import { create } from "zustand";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type QueueState = {
  /** The messages waiting for each session's turn to end, oldest first. */
  bySession: Record<string, QueuedMessage[]>;
  /** Replace a session's queue: what `queue-changed` or a queue command said it is now. */
  set(sessionId: string, items: QueuedMessage[]): void;
  /** Ask the core for the session's queue (a queue outlives the app: messages wait through a restart) and `set` it. */
  load(api: Api, sessionId: string): Promise<void>;
  reset(): void;
};

export const useQueue = create<QueueState>()((set, get) => ({
  bySession: {},
  set: (sessionId, items) => set(s => ({ bySession: { ...s.bySession, [sessionId]: items } })),
  load: async (api, sessionId) => get().set(sessionId, await api.sessionQueueList(sessionId)),
  reset: () => set({ bySession: {} }),
}));

resetters.push(() => useQueue.getState().reset());
