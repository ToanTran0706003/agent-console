import { create } from "zustand";
import type { Project } from "../bindings/Project";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type ProjectsState = {
  projects: Project[];
  loaded: boolean;
  load(api: Api): Promise<void>;
  /** Replace the list: `load` and the `projects-changed` event both end here. */
  setAll(projects: Project[]): void;
  reset(): void;
};

export const useProjects = create<ProjectsState>()(set => ({
  projects: [],
  loaded: false,
  load: async api => set({ projects: await api.projectsList(), loaded: true }),
  setAll: projects => set({ projects, loaded: true }),
  reset: () => set({ projects: [], loaded: false }),
}));

resetters.push(() => useProjects.getState().reset());
