import { useEffect } from "react";
import { create } from "zustand";
import type { HostSnapshot } from "../bindings/HostSnapshot";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { resetters } from "./registry";

export const useMonitor = create<{ local: HostSnapshot | null }>()(() => ({ local: null }));
resetters.push(() => useMonitor.setState({ local: null }));

const pollers = new WeakMap<Api, { users: number; stop: () => void }>();

/** One visible-only poller per API, shared by every mounted consumer. */
export function useMonitorPolling(): void {
  const api = useApi();
  useEffect(() => {
    let shared = pollers.get(api);
    if (!shared) {
      let live = true;
      let windowVisible = true;
      let timer: ReturnType<typeof setInterval> | undefined;
      let pending = false;
      let generation = 0;
      const visible = () => windowVisible && !document.hidden;
      const poll = async () => {
        if (!live || !visible() || pending) return;
        pending = true;
        const started = generation;
        try {
          const snapshots = await api.monitorSnapshot();
          if (live && visible() && started === generation) useMonitor.setState({ local: snapshots.find(s => s.host_id === "local") ?? null });
        } catch {
          // Keep the last reading; the next visible tick retries.
        } finally { if (started === generation) pending = false; }
      };
      const update = () => {
        if (visible() && timer === undefined) {
          void poll();
          timer = setInterval(() => void poll(), 5000);
        } else if (!visible()) {
          generation++;
          pending = false;
          clearInterval(timer);
          timer = undefined;
        }
      };
      const off = api.on("window-visible", value => { windowVisible = value; update(); });
      document.addEventListener("visibilitychange", update);
      update();
      shared = { users: 0, stop: () => {
        live = false;
        clearInterval(timer);
        off();
        document.removeEventListener("visibilitychange", update);
        useMonitor.setState({ local: null });
      } };
      pollers.set(api, shared);
    }
    shared.users++;
    return () => {
      if (--shared.users === 0) { shared.stop(); pollers.delete(api); }
    };
  }, [api]);
}
