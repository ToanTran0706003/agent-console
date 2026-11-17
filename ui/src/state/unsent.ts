import { create } from "zustand";
import { resetters } from "./registry";

/** What the user has typed for a session and not sent yet: the text and the files that go with it. */
export type Unsent = { text: string; attachments: string[] };

type UnsentState = {
  bySession: Record<string, Unsent | undefined>;
  /** Change the text and/or the files of a session's message; what is not in `patch` stays. */
  set(sessionId: string, patch: Partial<Unsent>): void;
  reset(): void;
};

/**
 * The message box of each session. It lives here, not in the box, so that opening the Terminal tab or another
 * session and coming back does not throw away what was being written.
 */
export const useUnsent = create<UnsentState>()(set => ({
  bySession: {},
  set: (sessionId, patch) => set(s => ({ bySession: { ...s.bySession, [sessionId]: { text: "", attachments: [], ...s.bySession[sessionId], ...patch } } })),
  reset: () => set({ bySession: {} }),
}));

resetters.push(() => useUnsent.getState().reset());
