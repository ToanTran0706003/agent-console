import { useCallback } from "react";
import { createStore, useStore } from "zustand";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useTranscript } from "../../state/transcript";

export type QuestionDraft = { picked: string[]; other: string; otherOn: boolean };
type Draft = { answers: QuestionDraft[]; reason: string; busy: boolean };
type Caret = { start: number; end: number; direction: "forward" | "backward" | "none"; restoreFocus: boolean };

function newEntry(seq: number) {
  return {
    seq,
    state: createStore<Draft>(() => ({ answers: [], reason: "", busy: false })),
    carets: new Map<number, Caret>(),
  };
}

export type RequestDraftEntry = ReturnType<typeof newEntry>;
const inactive = newEntry(-1);
const sessions = new Map<string, Map<string, RequestDraftEntry>>();

function entryFor(sessionId: string, request: TranscriptItem, waiting: boolean): RequestDraftEntry {
  const { event, seq } = request;
  if (!waiting || (event.type !== "question_asked" && event.type !== "permission_requested")) return inactive;
  let entries = sessions.get(sessionId);
  if (!entries) sessions.set(sessionId, entries = new Map());
  const key = `${event.type}:${event.request_id}`;
  const current = entries.get(key);
  if (current?.seq === seq) return current;
  const entry = newEntry(seq);
  entries.set(key, entry);
  return entry;
}

export function useRequestDraft(sessionId: string, request: TranscriptItem, waiting: boolean) {
  const entry = entryFor(sessionId, request, waiting);
  return { entry, draft: useStore(entry.state) };
}

useSessions.subscribe((current, previous) => {
  if (current.byId === previous.byId) return;
  for (const id of sessions.keys()) {
    if (previous.byId[id] && !current.byId[id]) sessions.delete(id);
  }
});

useTranscript.subscribe((current, previous) => {
  if (current.bySession === previous.bySession) return;
  for (const [sessionId, entries] of sessions) {
    const items = current.bySession[sessionId];
    if (!items || items === previous.bySession[sessionId]) continue;
    const oldest = Math.min(...Array.from(entries.values(), entry => entry.seq));
    for (let i = items.length - 1; i >= 0; i--) {
      const { event, seq } = items[i]!;
      if (seq <= oldest) break;
      if (event.type !== "question_resolved" && event.type !== "permission_resolved") continue;
      const kind = event.type === "question_resolved" ? "question_asked" : "permission_requested";
      const key = `${kind}:${event.request_id}`;
      const entry = entries.get(key);
      if (entry && entry.seq < seq) entries.delete(key);
    }
    if (!entries.size) sessions.delete(sessionId);
  }
});
resetters.push(() => sessions.clear());

export function useRequestCaret(entry: RequestDraftEntry, field = 0) {
  return useCallback((input: HTMLInputElement | null) => {
    if (!input) return;
    const caret = entry.carets.get(field);
    if (caret) {
      input.setSelectionRange(caret.start, caret.end, caret.direction);
      if (caret.restoreFocus) {
        caret.restoreFocus = false;
        const restoreFocus = () => {
          if (!input.isConnected || input.closest("[hidden], [inert]")) return;
          const { activeElement, body } = input.ownerDocument;
          if (activeElement !== body && activeElement !== input.closest(".permcard")) return;
          input.focus({ preventScroll: true });
          input.setSelectionRange(caret.start, caret.end, caret.direction);
        };
        // The first dock render can still be hidden while ChatView hands over the input.
        if (input.closest("[hidden], [inert]")) queueMicrotask(restoreFocus);
        else restoreFocus();
      }
    }
    return () => {
      const { selectionStart, selectionEnd, selectionDirection } = input;
      if (selectionStart === null || selectionEnd === null) return;
      const saved: Caret = {
        start: selectionStart, end: selectionEnd, direction: selectionDirection ?? "none",
        restoreFocus: input.value !== "" && input.ownerDocument.activeElement === input,
      };
      entry.carets.set(field, saved);
      // Restore focus on a move within this commit, not when the user reopens the session later.
      queueMicrotask(() => { saved.restoreFocus = false; });
    };
  }, [entry, field]);
}
