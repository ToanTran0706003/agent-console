import type { Api } from "../ipc/api";
import { useProjects } from "./projects";
import { useQueue } from "./queue";
import { subscribeSessions, useSessions } from "./sessions";
import { useSettings } from "./settings";
import { subscribeTeam } from "./team";
import { subscribeTranscript, useTranscript } from "./transcript";
import { useUi } from "./ui";
import { subscribeUsage } from "./usage";
import { subscribeLedger } from "./ledger";
import { useCommands } from "./commands";

/**
 * The one place where stores subscribe to core events (ARCHITECTURE §9). `App` calls it once in an effect and
 * runs the returned function on unmount; every later milestone adds its listeners here, never in `App`.
 */
export function wireStores(api: Api): () => void {
  const offs = [
    api.on("projects-changed", projects => {
      useProjects.getState().setAll(projects);
      // the core deletes a removed project's sessions with it and says nothing about them
      useSessions.getState().prune(projects.map(p => p.id));
    }),
    api.on("settings-changed", settings => useSettings.getState().set(settings)),
    subscribeSessions(api),
    subscribeTranscript(api),
    subscribeLedger(api),
    // the agent's text as it is written; the final text arrives as `transcript-appended` and ends the draft
    api.on("assistant-delta", ({ session_id, id, delta }) => useTranscript.getState().delta(session_id, id, delta)),
    // the messages waiting for the turn to end: queued, deleted, sent when the turn ended
    api.on("queue-changed", ({ session_id, items }) => useQueue.getState().set(session_id, items)),
    // the session on screen was deleted: the chat has nothing to show
    api.on("session-removed", ({ id }) => {
      if (useUi.getState().currentSessionId === id) useUi.setState({ currentSessionId: null });
    }),
    subscribeUsage(api),
    // a team lead's view and its pending spawn requests
    subscribeTeam(api),
    // what the agent of a session offers as slash commands, each time its process starts
    api.on("commands-changed", ({ session_id, commands }) => useCommands.getState().set(session_id, commands)),
  ];
  return () => {
    for (const off of offs) off();
  };
}
