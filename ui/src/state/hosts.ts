import { create } from "zustand";
import type { Host } from "../bindings/Host";
import type { Api } from "../ipc/api";
import { resetters } from "./registry";

type HostsState = {
  hosts: Host[];
  load(api: Api): Promise<void>;
  reset(): void;
};

export const useHosts = create<HostsState>()(set => ({
  hosts: [],
  load: async api => set({ hosts: await api.hostsList() }),
  reset: () => set({ hosts: [] }),
}));

resetters.push(() => useHosts.getState().reset());
