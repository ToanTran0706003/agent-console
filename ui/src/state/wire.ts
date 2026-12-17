import type { Api } from "../ipc/api";
import { useProjects } from "./projects";
import { useQueue } from "./queue";
import { subscribeSessions, useSessions } from "./sessions";
import { useSettings } from "./settings";
import { useTabs } from "./tabs";
import { subscribeTeam } from "./team";
import { endsDraft, useTranscript, type Draft } from "./transcript";
import { useUi } from "./ui";
import { flushDrafts, useUnsent } from "./unsent";
import { subscribeUsage } from "./usage";
import { subscribeLedger } from "./ledger";
import { useLedgerEdits } from "./ledgerEdits";
import { useCommands } from "./commands";
import { subscribeNav } from "./nav";

// Delivery views and the stores recover from the same window notification.
const resyncs = new WeakMap<Api, { listeners: Set<() => void>; off: () => void }>();
export function onWindowResync(api: Api, listener: () => void) {
  let entry = resyncs.get(api);
  if (!entry) {
    const listeners = new Set<() => void>();
    entry = { listeners, off: api.on("window-resync", () => listeners.forEach(run => run())) };
    resyncs.set(api, entry);
  }
  entry.listeners.add(listener);
  return () => {
    if (entry.listeners.delete(listener) && !entry.listeners.size) {
      entry.off();
      resyncs.delete(api);
    }
  };
}

/**
 * The one place where stores subscribe to core events (ARCHITECTURE §9). `App` calls it once in an effect and
 * runs the returned function on unmount; every later milestone adds its listeners here, never in `App`.
 */
export function wireStores(api: Api): () => void {
  // S-SH-4 (D10): remove a project's other tabs first, so selection never lands on another deleted session.
  const removeTabs = (ids: string[]) => {
    const current = useUi.getState().currentSessionId;
    for (const id of ids) if (id !== current) useTabs.getState().remove(id);
    // M27-T02: every tab of it goes, a file, diff or terminal tab on screen too
    if (current !== null && ids.includes(current)) useUi.getState().closeTabs([current], true);
  };
  const deltas = new Map<string, { id: string; chunks: string[] }>();
  let scheduled: (() => void) | undefined;
  const flush = () => {
    if (!deltas.size) return;
    const drafts: Record<string, Draft> = Object.fromEntries([...deltas].map(
      ([sessionId, { id, chunks }]) => [sessionId, { id, text: chunks.join("") }],
    ));
    deltas.clear();
    useTranscript.getState().publishDrafts(drafts);
  };
  const schedule = () => {
    if (scheduled) return;
    const finish = () => {
      if (scheduled !== finish) return;
      scheduled = undefined;
      cancelAnimationFrame(frame);
      clearTimeout(timer);
      flush();
    };
    const frame = requestAnimationFrame(finish);
    const timer = setTimeout(finish, 50);
    scheduled = finish;
  };
  // S-RS-1: events were dropped on their way here, and the core says so once (`window-resync`). The window reads again
  // what it shows: the sessions, the open session's newest page (marking nothing read) and its queue. The deltas still
  // in the frame's buffer are older than that page and go. A resync that comes during a pass makes one more pass after it.
  let resyncing = false;
  let again = false;
  const resync = async () => {
    if (resyncing) {
      again = true;
      return;
    }
    resyncing = true;
    try {
      do {
        again = false;
        const id = useUi.getState().currentSessionId;
        const buffered = id === null ? undefined : deltas.get(id);
        const reads: Promise<unknown>[] = [useSessions.getState().load(api)];
        if (id !== null) {
          reads.push(useTranscript.getState().reread(api, id).then(() => {
            if (buffered !== undefined && deltas.get(id) === buffered) deltas.delete(id);
          }));
          reads.push(useQueue.getState().load(api, id));
        }
        // ponytail: a read that fails leaves what is shown; the next resync or event brings it up to date.
        await Promise.all(reads.map(read => read.catch(() => undefined)));
      } while (again);
    } finally {
      resyncing = false;
    }
  };
  const offs = [
    subscribeNav(),
    api.on("ui-ping", seq => void api.uiPong(seq).catch(() => {})),
    onWindowResync(api, () => void resync()),
    api.on("session-removed", ({ id }) => {
      deltas.delete(id);
      useTranscript.getState().forget(id);
    }),
    api.on("projects-changed", projects => {
      useProjects.getState().setAll(projects);
      const deleted = Object.values(useSessions.getState().byId)
        .filter(session => !projects.some(project => project.id === session.project_id)).map(session => session.id);
      // the core deletes a removed project's sessions with it and says nothing about them
      useSessions.getState().prune(projects.map(p => p.id));
      removeTabs(deleted);
    }),
    api.on("settings-changed", settings => useSettings.getState().set(settings)),
    subscribeSessions(api),
    api.on("transcript-appended", ({ session_id, item }) => {
      const pending = deltas.get(session_id);
      const ended = pending !== undefined && endsDraft(pending.id, item.event);
      if (ended) deltas.delete(session_id);
      useTranscript.getState().append(session_id, item, ended);
      // The transcript records intent before the writer confirms delivery.
    }),
    subscribeLedger(api),
    api.on("app://quit-requested", () => void flushDrafts()),
    api.on("app://draft-flush-requested", () => {
      void flushDrafts().then(saved => {
        if (saved) return api.draftFlushComplete();
      }).catch(() => {});
    }),
    // the agent's text as it is written; the final text arrives as `transcript-appended` and ends the draft
    api.on("assistant-delta", ({ session_id, id, delta }) => {
      const pending = deltas.get(session_id);
      if (pending?.id === id) pending.chunks.push(delta);
      else {
        // Once a different id arrives, the previous draft is superseded even if its id comes back this frame.
        const draft = pending ? undefined : useTranscript.getState().drafts[session_id];
        deltas.set(session_id, { id, chunks: draft?.id === id ? [draft.text, delta] : [delta] });
      }
      schedule();
    }),
    // the messages waiting for the turn to end: queued, deleted, sent when the turn ended
    api.on("queue-changed", ({ session_id, items }) => {
      if (useUnsent.getState().sendingBySession[session_id]) {
        const previous = useQueue.getState().bySession[session_id] ?? [];
        const ids = new Set(previous.map(item => item.id));
        for (const item of items) {
          if (!ids.has(item.id) && useUnsent.getState().settleFromQueue(session_id, item.text, item.attachments)) break;
        }
      }
      useQueue.getState().set(session_id, items);
    }),
    // the session was deleted: its draft goes (the only way a draft is dropped), and the chat has nothing to show
    // The desktop core sends one per session of a removed project too. A list without a session (projects-changed, a
    // stale or partial load) never deletes a draft: only proof that the session is gone does.
    api.on("session-removed", ({ id }) => {
      useUnsent.getState().remove(id);
      useLedgerEdits.getState().remove(id);
      // S-SH-4: the core drops the tab row; closing here also persists the surviving selection.
      removeTabs([id]);
    }),
    subscribeUsage(api),
    // a team lead's view and its pending spawn requests
    subscribeTeam(api),
    // what the agent of a session offers as slash commands, each time its process starts
    api.on("commands-changed", ({ session_id, commands }) => {
      useCommands.getState().set(session_id, commands);
    }),
  ];
  const leaving = () => void flushDrafts();
  const hidden = () => { if (document.visibilityState === "hidden") leaving(); };
  document.addEventListener("visibilitychange", hidden);
  window.addEventListener("pagehide", leaving);
  return () => {
    document.removeEventListener("visibilitychange", hidden);
    window.removeEventListener("pagehide", leaving);
    for (const off of offs) off();
    scheduled?.();
  };
}
