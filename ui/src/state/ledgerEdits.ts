import { create } from "zustand";
import { persist, type PersistStorage } from "zustand/middleware";
import { resetters } from "./registry";

type StoredEdit = { draftId: string; text: string };
type StoredEdits = { bySession: Record<string, StoredEdit> };
type LedgerEdits = StoredEdits & {
  set(sessionId: string, draftId: string, text: string): void;
  remove(sessionId: string, draftId?: string): void;
};

const MAX_STORED_LENGTH = 200_000;

function cap(text: string): string {
  let end = Math.min(text.length, MAX_STORED_LENGTH);
  while (end > 0) {
    const last = text.charCodeAt(end - 1);
    if (last < 0xd800 || last > 0xdbff) break;
    end -= 1;
  }
  return text.slice(0, end);
}

const storage: PersistStorage<StoredEdits> = {
  getItem(name) {
    try {
      // The old format had no draft ID, so its edits cannot be restored safely.
      localStorage.removeItem("ac.ledgerEdits.v1");
      const raw = localStorage.getItem(name);
      const value = raw === null ? null : JSON.parse(raw);
      const bySession: unknown = value?.state?.bySession;
      if (value?.version !== 2 || !bySession || typeof bySession !== "object" || Array.isArray(bySession)) {
        return null;
      }
      const entries: [string, StoredEdit][] = [];
      for (const [id, edit] of Object.entries(bySession)) {
        if (typeof edit?.draftId !== "string" || !edit.draftId || typeof edit.text !== "string") return null;
        entries.push([id, { draftId: edit.draftId, text: cap(edit.text) }]);
      }
      return { version: 2, state: { bySession: Object.fromEntries(entries) } };
    } catch {
      return null;
    }
  },
  setItem(name, value) {
    try {
      if (Object.keys(value.state.bySession).length === 0) localStorage.removeItem(name);
      else localStorage.setItem(name, JSON.stringify(value));
    } catch {
      // Storage can be unavailable or full. The edit is still in memory.
    }
  },
  removeItem(name) {
    try {
      localStorage.removeItem(name);
    } catch {
      // Storage is unavailable.
    }
  },
};

export const useLedgerEdits = create<LedgerEdits>()(persist((set, get) => ({
  bySession: {},
  set(sessionId, draftId, text) {
    set(({ bySession }) => ({ bySession: { ...bySession, [sessionId]: { draftId, text } } }));
  },
  remove(sessionId, draftId) {
    const { bySession } = get();
    if (!Object.hasOwn(bySession, sessionId)) return;
    if (draftId !== undefined && bySession[sessionId]?.draftId !== draftId) return;
    const next = { ...bySession };
    delete next[sessionId];
    set({ bySession: next });
  },
}), {
  name: "ac.ledgerEdits.v2",
  version: 2,
  storage,
  partialize: ({ bySession }): StoredEdits => ({
    bySession: Object.fromEntries(Object.entries(bySession).map(([id, edit]) => [id, { ...edit, text: cap(edit.text) }])),
  }),
}));

resetters.push(() => useLedgerEdits.setState({ bySession: {} }));
