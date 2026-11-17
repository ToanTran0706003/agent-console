import { create } from "zustand";
import type { AgentCommand } from "../bindings/AgentCommand";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type CommandsState = {
  /** The slash commands each session's agent offers, in its order. A session that is not here has not been asked yet. */
  bySession: Record<string, AgentCommand[]>;
  /** Replace a session's list: what `commands-changed` or the core's answer said it is now. */
  set(sessionId: string, commands: AgentCommand[]): void;
  /** Ask the core (it keeps the list while the agent sleeps) and `set` the answer. */
  load(api: Api, sessionId: string): Promise<void>;
  reset(): void;
};

export const useCommands = create<CommandsState>()((set, get) => ({
  bySession: {},
  set: (sessionId, commands) => set(s => ({ bySession: { ...s.bySession, [sessionId]: commands } })),
  load: async (api, sessionId) => get().set(sessionId, await api.sessionCommands(sessionId)),
  reset: () => set({ bySession: {} }),
}));

resetters.push(() => useCommands.getState().reset());
