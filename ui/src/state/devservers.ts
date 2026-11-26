import { useEffect } from "react";
import { create } from "zustand";
import type { DevServer } from "../bindings/DevServer";
import type { Host } from "../bindings/Host";
import { t } from "../i18n";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { useMonitor } from "./monitor";
import { resetters } from "./registry";

/** S-OPS-11: how often the UI asks for a host's listening ports while it shows them (the core reads at most this often). */
export const DEV_SERVERS_MS = 20_000;

const EMPTY: DevServer[] = [];

/** The last listing of each host someone on screen shows, sorted by port. */
export const useDevServers = create<{ byHost: Record<string, DevServer[]> }>()(() => ({ byHost: {} }));
resetters.push(() => useDevServers.setState({ byHost: {} }));

/** One reader per api and host, however many cards show it. */
const readers = new WeakMap<Api, Map<string, { users: number; stop(): void }>>();

function share(api: Api, hostId: string): () => void {
  let hosts = readers.get(api);
  if (!hosts) readers.set(api, (hosts = new Map()));
  let reader = hosts.get(hostId);
  if (!reader) {
    let live = true;
    const put = (list: DevServer[]) => {
      if (live) useDevServers.setState(s => ({ byHost: { ...s.byHost, [hostId]: list } }));
    };
    // A failed read shows nothing: a port that may have stopped listening must not stay on a card.
    const read = () => void api.devServers(hostId).then(list => put([...list].sort((a, b) => a.port - b.port)), () => put(EMPTY));
    read();
    const timer = setInterval(read, DEV_SERVERS_MS);
    reader = {
      users: 0,
      stop() {
        live = false;
        clearInterval(timer);
        useDevServers.setState(s => {
          const byHost = { ...s.byHost };
          delete byHost[hostId];
          return { byHost };
        });
      },
    };
    hosts.set(hostId, reader);
  }
  const mine = reader;
  mine.users++;
  return () => {
    if (--mine.users > 0) return;
    mine.stop();
    hosts!.delete(hostId);
  };
}

/** The listening ports of `hostId` (none for `null`), read every 20 s while a caller is mounted and the app is visible. */
export function useHostDevServers(hostId: string | null): DevServer[] {
  const api = useApi();
  const visible = useMonitor(s => s.windowVisible);
  useEffect(() => (hostId && visible ? share(api, hostId) : undefined), [api, hostId, visible]);
  return useDevServers(s => (hostId ? s.byHost[hostId] : undefined) ?? EMPTY);
}

/** Opens a dev server in the browser: through the host's forward over SSH (S-VM-12), else at localhost (this computer, WSL). */
export async function openDevServer(api: Api, host: Pick<Host, "id" | "kind">, port: number): Promise<void> {
  const local = host.kind === "ssh" ? await api.portForward(host.id, port) : port;
  if (!Number.isInteger(local) || local < 1 || local > 65535) throw new Error(t("vm22.invalidForward"));
  await api.openUrl(`http://localhost:${local}`);
}
