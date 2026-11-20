import { useEffect, type RefObject } from "react";
import { create } from "zustand";
import type { HostSnapshot } from "../bindings/HostSnapshot";
import type { SessionUsage } from "../bindings/SessionUsage";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { resetters } from "./registry";
import { locales, type t as translate } from "../i18n";
import { useUi } from "./ui";

export function formatRam(t: typeof translate, mb: number): string {
  return Math.round(mb) >= 1024
    ? t("vm10.gb", { value: formatGb(mb) })
    : t("vm10.mb", { value: Math.round(mb) });
}

export function formatGb(mb: number): string {
  return new Intl.NumberFormat(locales[useUi.getState().language], { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(mb / 1024);
}

export const useMonitor = create<{ local: HostSnapshot | null; snapshots: Record<string, HostSnapshot>; sessions: Record<string, SessionUsage>; sessionsLoaded: boolean; windowVisible: boolean }>()(() => ({ local: null, snapshots: {}, sessions: {}, sessionsLoaded: false, windowVisible: true }));
resetters.push(() => useMonitor.setState({ local: null, snapshots: {}, sessions: {}, sessionsLoaded: false, windowVisible: true }));

const pollers = new WeakMap<Api, { users: number; sessionUsers: number; poll: () => void; stop: () => void }>();

/** One visible-only poller per API, shared by every mounted consumer. */
export function useMonitorPolling({ sessions = false }: { sessions?: boolean } = {}): void {
  const api = useApi();
  useEffect(() => {
    let shared = pollers.get(api);
    if (!shared) {
      let live = true;
      let windowVisible = useMonitor.getState().windowVisible;
      let timer: ReturnType<typeof setInterval> | undefined;
      let snapshotPending = false;
      let sessionsPending = false;
      let generation = 0;
      const visible = () => windowVisible && !document.hidden;
      const poll = () => {
        if (!live || !visible()) return;
        const started = generation;
        let queued = false;
        let patch: Partial<ReturnType<typeof useMonitor.getState>> = {};
        const merge = (result: typeof patch) => {
          Object.assign(patch, result);
          if (queued) return;
          queued = true;
          void Promise.resolve().then(() => {
            queued = false;
            if (live && visible() && started === generation) useMonitor.setState(patch);
            patch = {};
          });
        };
        if (!snapshotPending) {
          snapshotPending = true;
          void api.monitorSnapshot().then(value => {
            merge({ local: value.find(s => s.host_id === "local") ?? null, snapshots: Object.fromEntries(value.map(s => [s.host_id, s])) });
          }, () => { /* Keep the last reading until the next tick. */ }).finally(() => {
            if (started === generation) snapshotPending = false;
          });
        }
        if (shared!.sessionUsers > 0 && !sessionsPending) {
          sessionsPending = true;
          void api.monitorSessions().then(value => {
            merge({ sessions: Object.fromEntries(value.map(s => [s.session_id, s])), sessionsLoaded: true });
          }, () => { /* Keep the last reading until the next tick. */ }).finally(() => {
            if (started === generation) sessionsPending = false;
          });
        }
      };
      const update = () => {
        if (visible() && timer === undefined) {
          void poll();
          timer = setInterval(() => void poll(), 5000);
        } else if (!visible()) {
          generation++;
          snapshotPending = false;
          sessionsPending = false;
          clearInterval(timer);
          timer = undefined;
        }
      };
      const off = api.on("window-visible", value => { windowVisible = value; useMonitor.setState({ windowVisible: value }); update(); });
      document.addEventListener("visibilitychange", update);
      shared = { users: 0, sessionUsers: 0, poll: () => { update(); poll(); }, stop: () => {
        live = false;
        clearInterval(timer);
        off();
        document.removeEventListener("visibilitychange", update);
        useMonitor.setState({ local: null, snapshots: {}, sessions: {}, sessionsLoaded: false, windowVisible: true });
      } };
      pollers.set(api, shared);
    }
    shared.users++;
    if (sessions) shared.sessionUsers++;
    if (shared.users === 1 || (sessions && shared.sessionUsers === 1)) shared.poll();
    return () => {
      if (sessions) shared.sessionUsers--;
      if (--shared.users === 0) { shared.stop(); pollers.delete(api); }
    };
  }, [api, sessions]);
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
