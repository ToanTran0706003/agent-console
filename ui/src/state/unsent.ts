import { create } from "zustand";
import type { ComposerDraft } from "../bindings/ComposerDraft";
import type { Api } from "../ipc/api";
import { currentApi } from "../ipc/context";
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
  loadErrors: Record<string, boolean | undefined>;
  saveErrors: Record<string, boolean | undefined>;
  missingAttachments: Record<string, string[] | undefined>;
  /** Change the text and/or the files of a session's message; what is not in `patch` stays. */
  set(sessionId: string, patch: Partial<Unsent>): void;
  beginSend(sessionId: string, draft: Unsent, steer: boolean, afterSeq: number | null, expect: Sending["expect"]): boolean;
  markUncertain(sessionId: string, draft: Unsent): void;
  settleFromQueue(sessionId: string, text: string, attachments: string[]): boolean;
  finishSend(sessionId: string, draft: Unsent, restore?: Unsent): boolean;
  remove(sessionId: string): void;
  reset(): void;
};

const MAX_DRAFT_LENGTH = 200_000;
export const DRAFT_SAVE_MS = 500;
const LEGACY_KEY = "ac.unsent.v1";
type LegacyDrafts = Record<string, { text: string }>;
type Save = { put: ComposerDraft } | { remove: number };
type Persistence = {
  api: Api;
  loaded: boolean;
  saved: ComposerDraft | null;
  loading?: Promise<void>;
  beforeLoad?: Partial<Unsent>;
  dirty?: boolean;
  timer?: ReturnType<typeof setTimeout>;
  attempt?: Save;
  writing?: Promise<boolean>;
};
const entries = new Map<string, Persistence>();

function cap(text: string): string {
  let end = Math.min(text.length, MAX_DRAFT_LENGTH);
  while (end > 0) {
    const last = text.charCodeAt(end - 1);
    if (last < 0xd800 || last > 0xdbff) break;
    end -= 1;
  }
  return text.slice(0, end);
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasOnly<K extends string>(value: unknown, key: K): value is Record<K, unknown> {
  return isObject(value) && Object.keys(value).length === 1 && Object.hasOwn(value, key);
}

function readLegacy(): LegacyDrafts | null | undefined {
  let raw: string | null;
  try {
    raw = localStorage.getItem(LEGACY_KEY);
  } catch {
    return null;
  }
  if (raw === null) return;
  try {
    const value: unknown = JSON.parse(raw);
    if (!isObject(value) || Object.keys(value).length !== 2 || value.version !== 1) return;
    if (!hasOnly(value.state, "bySession") || !isObject(value.state.bySession)) return;
    const bySession: LegacyDrafts = Object.create(null);
    for (const [id, draft] of Object.entries(value.state.bySession)) {
      if (!hasOnly(draft, "text") || typeof draft.text !== "string") return;
      bySession[id] = { text: draft.text };
    }
    return bySession;
  } catch {
    // The original bytes stay available for recovery.
  }
}

function clearImported(sessionId: string, imported: string): void {
  try {
    const legacy = readLegacy();
    if (legacy?.[sessionId]?.text !== imported) return;
    delete legacy[sessionId];
    if (Object.keys(legacy).length === 0) localStorage.removeItem(LEGACY_KEY);
    else localStorage.setItem(LEGACY_KEY, JSON.stringify({ version: 1, state: { bySession: legacy } }));
  } catch {
    // A later load can confirm the same import again.
  }
}

function setError(field: "loadErrors" | "saveErrors", id: string, failed: boolean): void {
  if (Boolean(useUnsent.getState()[field][id]) !== failed) {
    useUnsent.setState(state => ({ [field]: { ...state[field], [id]: failed } }));
  }
}

function setEditing(id: string, draft: Unsent, bySession = useUnsent.getState().bySession) {
  const next = { ...bySession };
  if (draft.text || draft.attachments.length > 0) next[id] = draft;
  else delete next[id];
  return next;
}

function checkAttachments(id: string, entry: Persistence): void {
  const saved = entry.saved;
  const missing = saved?.attachments.length ? entry.api.draftAttachmentsMissing("session", id) : Promise.resolve([]);
  void missing.then(paths => {
    if (entries.get(id) === entry && entry.saved === saved) {
      useUnsent.setState(state => ({ missingAttachments: { ...state.missingAttachments, [id]: paths } }));
    }
  }, () => { /* Keep the last known status if the check fails. */ });
}

export function hydrateDraft(api: Api, id: string, retry = false): Promise<void> {
  let entry = entries.get(id);
  if (!entry) {
    entry = { api, loaded: false, saved: null };
    entries.set(id, entry);
  }
  if (entry.loaded || (!retry && useUnsent.getState().loadErrors[id])) return Promise.resolve();
  const target = entry;
  return entry.loading ??= Promise.resolve().then(() => loadDraft(id, target));
}

async function loadDraft(id: string, entry: Persistence): Promise<void> {
  try {
    let saved = await entry.api.draftGet("session", id);
    if (entries.get(id) !== entry) return;
    const legacy = readLegacy()?.[id]?.text;
    if (legacy) {
      const imported = cap(legacy);
      if (!saved) {
        saved = await entry.api.draftPut({ kind: "session", session_id: id, text: imported, attachments: [], revision: 1 });
        if (entries.get(id) !== entry) return;
        if (saved.revision !== 1 || saved.text !== imported || saved.attachments.length !== 0) {
          throw new Error("Draft import was not confirmed");
        }
      }
      if (saved.revision === 1 && saved.text === imported && saved.attachments.length === 0) {
        clearImported(id, legacy);
      }
    }
    entry.saved = saved;
    entry.loaded = true;
    const sending = useUnsent.getState().sendingBySession[id];
    const draft = { text: sending ? "" : saved?.text ?? "", attachments: sending ? [] : saved?.attachments ?? [], ...entry.beforeLoad };
    entry.beforeLoad = undefined;
    useUnsent.setState({ bySession: setEditing(id, draft) });
    setError("loadErrors", id, false);
    checkAttachments(id, entry);
  } catch {
    if (entries.get(id) === entry) setError("loadErrors", id, true);
  } finally {
    entry.loading = undefined;
  }
}

function scheduleSave(id: string, patch: Partial<Unsent>): void {
  let entry = entries.get(id);
  if (!entry) {
    void hydrateDraft(currentApi(), id);
    entry = entries.get(id)!;
  }
  if (!entry.loaded) entry.beforeLoad = { ...entry.beforeLoad, ...patch };
  entry.dirty = true;
  clearTimeout(entry.timer);
  entry.timer = setTimeout(() => {
    entry.timer = undefined;
    void saveDraft(id, entry);
  }, DRAFT_SAVE_MS);
}

export function hasPendingDraft(id: string): boolean {
  const entry = entries.get(id);
  return Boolean(entry?.dirty || entry?.attempt || entry?.writing);
}

export async function flushDrafts(sessionId?: string): Promise<boolean> {
  const pending = [...entries].filter(([id]) => (sessionId === undefined || id === sessionId) && hasPendingDraft(id));
  const saved = await Promise.all(pending.map(([id, entry]) => saveDraft(id, entry, true)));
  return saved.every(Boolean);
}

async function saveDraft(id: string, entry: Persistence, force = false): Promise<boolean> {
  if (force) {
    clearTimeout(entry.timer);
    entry.timer = undefined;
  }
  if (entry.loading) await entry.loading;
  if (entries.get(id) !== entry) return true;
  if (!entry.loaded) return false;
  if (entry.writing && !await entry.writing) return false;
  if (entries.get(id) !== entry) return true;
  if (!force && entry.timer !== undefined) return true;
  if (!entry.attempt && entry.dirty) {
    const draft = useUnsent.getState().bySession[id];
    const previous = entry.saved?.revision;
    const legacy = !draft && previous !== undefined ? readLegacy() : undefined;
    // A confirmed empty row keeps a surviving legacy copy from restoring text the user cleared.
    if (draft || legacy === null || legacy?.[id]?.text) {
      entry.attempt = { put: {
        kind: "session", session_id: id, text: cap(draft?.text ?? ""), attachments: [...(draft?.attachments ?? [])], revision: (previous ?? 0) + 1,
      } };
    } else if (previous !== undefined) entry.attempt = { remove: previous };
    entry.dirty = false;
  }
  if (!entry.attempt) return true;
  // Retry the exact request if SQLite wrote it but the response went missing.
  entry.writing ??= commitDraft(id, entry, entry.attempt);
  if (!await entry.writing) return false;
  return !entry.dirty || (!force && entry.timer !== undefined) || saveDraft(id, entry, force);
}

async function commitDraft(id: string, entry: Persistence, attempt: Save): Promise<boolean> {
  try {
    if ("put" in attempt) entry.saved = await entry.api.draftPut(attempt.put);
    else {
      await entry.api.draftRemove("session", id, attempt.remove);
      entry.saved = null;
    }
    entry.attempt = undefined;
    if (entries.get(id) === entry) {
      setError("saveErrors", id, false);
      checkAttachments(id, entry);
    }
    return true;
  } catch {
    if (entries.get(id) === entry) setError("saveErrors", id, true);
    return false;
  } finally {
    entry.writing = undefined;
  }
}

/**
 * The message box of each session. It lives here, not in the box, so that opening the Terminal tab or another
 * session and coming back does not throw away what was being written.
 */
export const useUnsent = create<UnsentState>((set, get) => ({
  bySession: {},
  sendingBySession: {},
  loadErrors: {},
  saveErrors: {},
  missingAttachments: {},
  set(sessionId, patch) {
    const { bySession } = get();
    const current = Object.hasOwn(bySession, sessionId) ? bySession[sessionId] : undefined;
    const text = patch.text ?? current?.text ?? "";
    const attachments = patch.attachments ?? current?.attachments ?? [];
    set({ bySession: setEditing(sessionId, { text, attachments }, bySession) });
    scheduleSave(sessionId, patch);
  },
  beginSend(sessionId, draft, steer, afterSeq, expect) {
    const { bySession, sendingBySession } = get();
    if (Object.hasOwn(sendingBySession, sessionId)) return false;
    const remaining = { ...bySession };
    delete remaining[sessionId];
    set({ bySession: remaining, sendingBySession: { ...sendingBySession,
      [sessionId]: { draft, steer, afterSeq, expect, startedAt: Date.now(), uncertain: false, clientId: crypto.randomUUID() } } });
    const entry = entries.get(sessionId);
    if (entry) {
      clearTimeout(entry.timer);
      entry.timer = undefined;
      entry.dirty = false;
      entry.beforeLoad = undefined;
    }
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
    set({ sendingBySession: remaining });
    if (restore) get().set(sessionId, restore);
    else if (!bySession[sessionId]) {
      scheduleSave(sessionId, { text: "", attachments: [] });
      void flushDrafts(sessionId);
    }
    return true;
  },
  remove(sessionId) {
    clearTimeout(entries.get(sessionId)?.timer);
    entries.delete(sessionId);
    const { sendingBySession, loadErrors, saveErrors, missingAttachments } = get();
    const sending = { ...sendingBySession };
    const loads = { ...loadErrors };
    const saves = { ...saveErrors };
    const missing = { ...missingAttachments };
    delete sending[sessionId];
    delete loads[sessionId];
    delete saves[sessionId];
    delete missing[sessionId];
    set({ bySession: setEditing(sessionId, { text: "", attachments: [] }), sendingBySession: sending,
      loadErrors: loads, saveErrors: saves, missingAttachments: missing });
  },
  reset() {
    for (const entry of entries.values()) clearTimeout(entry.timer);
    entries.clear();
    set({ bySession: {}, sendingBySession: {}, loadErrors: {}, saveErrors: {}, missingAttachments: {} });
  },
}));

resetters.push(() => useUnsent.getState().reset());
