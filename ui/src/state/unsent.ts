import { create } from "zustand";
import { persist, type PersistStorage, type StorageValue } from "zustand/middleware";
import { resetters } from "./registry";

/** What the user has typed for a session and not sent yet: the text and the files that go with it. */
export type Unsent = { text: string; attachments: string[] };
export type Sending = {
  draft: Unsent; steer: boolean; afterSeq: number | null; expect: "transcript" | "queue";
  startedAt: number; uncertain: boolean; clientId: string;
};

type UnsentState = {
  bySession: Record<string, Unsent | undefined>;
  sendingBySession: Record<string, Sending | undefined>;
  /** Change the text and/or the files of a session's message; what is not in `patch` stays. */
  set(sessionId: string, patch: Partial<Unsent>): void;
  beginSend(sessionId: string, draft: Unsent, steer: boolean, afterSeq: number | null, expect: Sending["expect"]): boolean;
  markUncertain(sessionId: string, draft: Unsent): void;
  settleFromQueue(sessionId: string, text: string, attachments: string[]): boolean;
  finishSend(sessionId: string, draft: Unsent, restore?: Unsent): boolean;
  remove(sessionId: string): void;
  prune(keep: (sessionId: string) => boolean): void;
  reset(): void;
};

const MAX_DRAFT_LENGTH = 200_000;
export const DRAFT_SAVE_MS = 500;
type StoredDrafts = { bySession: Record<string, Pick<Unsent, "text">> };
type PendingDrafts = Pick<UnsentState, "bySession" | "sendingBySession">;
let pending: { name: string; value: StorageValue<PendingDrafts> } | undefined;
let saveTimer: ReturnType<typeof setTimeout> | undefined;

export function flushDrafts(): void {
  clearTimeout(saveTimer);
  saveTimer = undefined;
  const next = pending;
  pending = undefined;
  if (!next) return;
  try {
    const bySession = textOnly(next.value.state);
    // No drafts, no key: sent or explicitly removed text must not return after a reload.
    if (Object.keys(bySession).length === 0) localStorage.removeItem(next.name);
    else localStorage.setItem(next.name, JSON.stringify({ version: next.value.version, state: { bySession } }));
  } catch {
    // Storage may be unavailable or full. The draft is still available in memory.
  }
}

function cap(text: string): string {
  let end = Math.min(text.length, MAX_DRAFT_LENGTH);
  while (end > 0) {
    const last = text.charCodeAt(end - 1);
    if (last < 0xd800 || last > 0xdbff) break;
    end -= 1;
  }
  return text.slice(0, end);
}

function textOnly({ bySession, sendingBySession }: PendingDrafts): StoredDrafts["bySession"] {
  const ids = new Set([...Object.keys(bySession), ...Object.keys(sendingBySession)]);
  const drafts: StoredDrafts["bySession"] = Object.create(null);
  for (const id of ids) {
    const sending = sendingBySession[id]?.draft.text;
    const editing = bySession[id]?.text;
    // ponytail: past the cap the in-flight text wins over what was typed after it; both stay in memory until reload.
    const text = cap(sending && editing ? `${sending}\n${editing}` : sending || editing || "");
    if (text) drafts[id] = { text };
  }
  return drafts;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasOnly<K extends string>(value: unknown, key: K): value is Record<K, unknown> {
  return isObject(value) && Object.keys(value).length === 1 && Object.hasOwn(value, key);
}

const storage: PersistStorage<PendingDrafts> = {
  getItem(name) {
    try {
      const raw = localStorage.getItem(name);
      if (raw === null) return null;
      const value: unknown = JSON.parse(raw);
      if (!isObject(value) || Object.keys(value).length !== 2 || value.version !== 1) return null;
      if (!hasOnly(value.state, "bySession") || !isObject(value.state.bySession)) return null;
      const bySession: StoredDrafts["bySession"] = Object.create(null);
      for (const [id, draft] of Object.entries(value.state.bySession)) {
        if (!hasOnly(draft, "text") || typeof draft.text !== "string") return null;
        if (draft.text) bySession[id] = { text: draft.text };
      }
      return { version: 1, state: {
        bySession: Object.fromEntries(Object.entries(bySession).map(([id, draft]) => [id, { ...draft, attachments: [] }])),
        sendingBySession: {},
      } };
    } catch {
      return null;
    }
  },
  setItem(name, value) {
    pending = { name, value };
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flushDrafts, DRAFT_SAVE_MS);
  },
  removeItem(name) {
    if (pending?.name === name) {
      pending = undefined;
      clearTimeout(saveTimer);
      saveTimer = undefined;
    }
    try {
      localStorage.removeItem(name);
    } catch {
      // Storage is unavailable.
    }
  },
};

/**
 * The message box of each session. It lives here, not in the box, so that opening the Terminal tab or another
 * session and coming back does not throw away what was being written.
 */
export const useUnsent = create<UnsentState>()(persist((set, get) => ({
  bySession: {},
  sendingBySession: {},
  set(sessionId, patch) {
    const { bySession } = get();
    const current = Object.hasOwn(bySession, sessionId) ? bySession[sessionId] : undefined;
    const text = patch.text ?? current?.text ?? "";
    const attachments = patch.attachments ?? current?.attachments ?? [];
    if (!text && attachments.length === 0) {
      if (current) {
        const remaining = { ...bySession };
        delete remaining[sessionId];
        set({ bySession: remaining });
      }
      return;
    }
    set({ bySession: { ...bySession, [sessionId]: { text, attachments } } });
  },
  // Keep the submitted draft on disk while the composer accepts the next message.
  beginSend(sessionId, draft, steer, afterSeq, expect) {
    const { bySession, sendingBySession } = get();
    if (Object.hasOwn(sendingBySession, sessionId)) return false;
    const remaining = { ...bySession };
    delete remaining[sessionId];
    set({ bySession: remaining, sendingBySession: { ...sendingBySession,
      [sessionId]: { draft, steer, afterSeq, expect, startedAt: Date.now(), uncertain: false, clientId: crypto.randomUUID() } } });
    flushDrafts(); // A crash immediately after Send must preserve the submitted text.
    return true;
  },
  markUncertain(sessionId, draft) {
    const { sendingBySession } = get();
    const sending = sendingBySession[sessionId];
    if (sending?.draft !== draft || sending.uncertain) return;
    set({ sendingBySession: { ...sendingBySession, [sessionId]: { ...sending, uncertain: true } } });
  },
  settleFromQueue(sessionId, text, attachments) {
    const sending = get().sendingBySession[sessionId];
    if (sending?.expect !== "queue" || text !== sending.draft.text.trim()) return false;
    const files = sending.draft.attachments;
    if (files.length !== attachments.length || files.some((file, index) => file !== attachments[index])) return false;
    return get().finishSend(sessionId, sending.draft);
  },
  finishSend(sessionId, draft, restore) {
    const { bySession, sendingBySession } = get();
    if (sendingBySession[sessionId]?.draft !== draft) return false;
    const remaining = { ...sendingBySession };
    delete remaining[sessionId];
    set(restore
      ? { bySession: { ...bySession, [sessionId]: restore }, sendingBySession: remaining }
      : { sendingBySession: remaining });
    flushDrafts();
    return true;
  },
  remove(sessionId) {
    get().prune(id => id !== sessionId);
  },
  prune(keep) {
    const { bySession, sendingBySession } = get();
    const drafts = Object.entries(bySession);
    const sending = Object.entries(sendingBySession);
    const keptDrafts = drafts.filter(([id]) => keep(id));
    const keptSending = sending.filter(([id]) => keep(id));
    if (keptDrafts.length !== drafts.length || keptSending.length !== sending.length) {
      set({ bySession: Object.fromEntries(keptDrafts), sendingBySession: Object.fromEntries(keptSending) });
      flushDrafts();
    }
  },
  reset: () => { set({ bySession: {}, sendingBySession: {} }); flushDrafts(); },
}), {
  name: "ac.unsent.v1",
  version: 1,
  storage,
  partialize: s => ({ bySession: s.bySession, sendingBySession: s.sendingBySession }),
  merge: (stored, current) => {
    const bySession = (stored as StoredDrafts | undefined)?.bySession;
    if (!bySession) return current;
    return {
      ...current,
      bySession: Object.fromEntries(Object.entries(bySession).map(([id, draft]) =>
        [id, { text: draft.text, attachments: current.bySession[id]?.attachments ?? [] }],
      )),
    };
  },
}));

resetters.push(() => useUnsent.getState().reset());
