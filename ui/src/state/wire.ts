import type { Api } from "../ipc/api";
import { useProjects } from "./projects";
import { subscribeSessions, useSessions } from "./sessions";
import { useSettings } from "./settings";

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
  ];
  return () => {
    for (const off of offs) off();
  };
}
