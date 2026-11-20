import { useEffect, type RefObject } from "react";
import { create } from "zustand";
import type { HostSnapshot } from "../bindings/HostSnapshot";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { resetters } from "./registry";

export const useMonitor = create<{ local: HostSnapshot | null; snapshots: Record<string, HostSnapshot>; windowVisible: boolean }>()(() => ({ local: null, snapshots: {}, windowVisible: true }));
resetters.push(() => useMonitor.setState({ local: null, snapshots: {}, windowVisible: true }));

const pollers = new WeakMap<Api, { users: number; stop: () => void }>();

/** One visible-only poller per API, shared by every mounted consumer. */
export function useMonitorPolling(): void {
  const api = useApi();
  useEffect(() => {
    let shared = pollers.get(api);
    if (!shared) {
      let live = true;
      let windowVisible = useMonitor.getState().windowVisible;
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
          if (live && visible() && started === generation) useMonitor.setState({ local: snapshots.find(s => s.host_id === "local") ?? null, snapshots: Object.fromEntries(snapshots.map(s => [s.host_id, s])) });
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
      const off = api.on("window-visible", value => { windowVisible = value; useMonitor.setState({ windowVisible: value }); update(); });
      document.addEventListener("visibilitychange", update);
      update();
      shared = { users: 0, stop: () => {
        live = false;
        clearInterval(timer);
        off();
        document.removeEventListener("visibilitychange", update);
        useMonitor.setState({ local: null, snapshots: {}, windowVisible: true });
      } };
      pollers.set(api, shared);
    }
    shared.users++;
    return () => {
      if (--shared.users === 0) { shared.stop(); pollers.delete(api); }
    };
  }, [api]);
}

/** Renew remote leases only while the consumer is on screen and the app is visible. */
export function useMonitorWatch(hostId: string, element?: RefObject<HTMLElement | null>): void {
  const api = useApi();
  const windowVisible = useMonitor(s => s.windowVisible);
  useEffect(() => {
    if (hostId === "local") return;
    let onScreen = !element || typeof IntersectionObserver === "undefined";
    let timer: ReturnType<typeof setInterval> | undefined;
    const watch = () => { void api.monitorWatch(hostId).catch(() => { /* Retry on the next visible tick. */ }); };
    const update = () => {
      if (onScreen && windowVisible && !document.hidden) {
        if (timer === undefined) { watch(); timer = setInterval(watch, 20000); }
      } else { clearInterval(timer); timer = undefined; }
    };
    const observer = element?.current && typeof IntersectionObserver !== "undefined"
      ? new IntersectionObserver(entries => { onScreen = entries.at(-1)?.isIntersecting ?? false; update(); }) : null;
    if (element?.current) observer?.observe(element.current);
    document.addEventListener("visibilitychange", update);
    update();
    return () => { clearInterval(timer); observer?.disconnect(); document.removeEventListener("visibilitychange", update); };
  }, [api, hostId, windowVisible, element]);
}
