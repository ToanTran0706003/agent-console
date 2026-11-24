import { create } from "zustand";
import type { Project } from "../bindings/Project";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type ProjectsState = {
  loading: boolean;
  error: { cause: unknown } | null;
  projects: Project[];
  loaded: boolean;
  load(api: Api): Promise<void>;
  /** Replace the list: `load` and the `projects-changed` event both end here. */
  setAll(projects: Project[]): void;
  reset(): void;
};

let latestLoad = 0;

export const useProjects = create<ProjectsState>()(set => ({
  projects: [],
  loaded: false,
  loading: false,
  error: null,
  load: async api => {
    const load = ++latestLoad;
    set({ loading: true });
    try {
      const projects = await api.projectsList();
      if (load === latestLoad) set({ projects, loaded: true, error: null, loading: false });
    } catch (error) {
      if (load === latestLoad) set({ error: { cause: error }, loading: false });
      throw error;
    }
  },
  setAll: projects => set({ projects }),
  reset: () => {
    latestLoad++;
    set({ projects: [], loaded: false, loading: false, error: null });
  },
}));

resetters.push(() => useProjects.getState().reset());
