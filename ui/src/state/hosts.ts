import { create } from "zustand";
import type { Host } from "../bindings/Host";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type HostsState = {
  loading: boolean;
  error: { cause: unknown } | null;
  hosts: Host[];
  load(api: Api): Promise<void>;
  reset(): void;
};

let latestLoad = 0;

export const useHosts = create<HostsState>()(set => ({
  hosts: [],
  loading: false,
  error: null,
  load: async api => {
    const load = ++latestLoad;
    set({ loading: true });
    try {
      const hosts = await api.hostsList();
      if (load === latestLoad) set({ hosts, error: null, loading: false });
    } catch (error) {
      if (load === latestLoad) set({ error: { cause: error }, loading: false });
      throw error;
    }
  },
  reset: () => {
    latestLoad++;
    set({ hosts: [], loading: false, error: null });
  },
}));

resetters.push(() => useHosts.getState().reset());
