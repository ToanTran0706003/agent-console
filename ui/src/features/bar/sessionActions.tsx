import { useEffect, useState, type ReactNode } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { openDevServer, useHostDevServers } from "../../state/devservers";
import { useHosts } from "../../state/hosts";
import { useMonitor } from "../../state/monitor";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { flash } from "../../ui/flash";
import type { MenuItem } from "../../ui/Menu";
import { runningWorkers } from "../sidebar/SessionMenu";
import { BUSY, SleepConfirm } from "../sidebar/SleepConfirm";
import { StopLeadDialog, sleepLead } from "../team/StopLeadDialog";

/** A running agent can be put to sleep from here; starting, asleep, ended and disconnected sessions cannot (as in the old header). */
const SLEEPS: SessionState[] = ["working", "needs_permission", "waiting_input"];

/**
 * M22-T01n: the actions of the removed session header, for the commands menu: open the worktree in VS Code (through the
 * session's host when it is remote, which must be up), open each of this session's dev servers (S-OPS-11), compact an idle
 * chat (S-CX-2), and Sleep while the agent runs (with the team question of S-TEAM-9 and the confirmation of S-SE-10).
 * `session` is the open session while the chat view shows it, else undefined. The dialogs belong to the session they were asked about.
 */
export function useSessionActions(session: Session | undefined): { items: MenuItem[]; dialogs: ReactNode } {
  const t = useT();
  const api = useApi();
  const hosts = useHosts(x => x.hosts);
  const host = session ? hosts.find(h => h.id === session.host_id) : undefined;
  const hostRunning = useMonitor(x => !!session && x.snapshots[session.host_id]?.state === "running");
  const servers = useHostDevServers(session?.host_id ?? null).filter(server => server.sessionId === session?.id);
  const confirmRunning = useSettings(x => x.settings?.general.confirm_close_running) ?? SETTINGS_BLOCK_DEFAULTS.general.confirm_close_running;
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [askId, setAskId] = useState<string | null>(null);
  const confirmState = useSessions(x => (confirmId ? x.byId[confirmId]?.state : undefined));
  const askState = useSessions(x => (askId ? x.byId[askId]?.state : undefined));
  const workers = useSessions(x => (askId ? runningWorkers(x.byId, askId).length : 0));
  // a question goes with the Sleep it belongs to: once that session no longer runs, the question is gone
  const confirming = confirmId !== null && confirmState !== undefined && SLEEPS.includes(confirmState);
  const asking = askId !== null && askState !== undefined && SLEEPS.includes(askState);
  useEffect(() => { if (confirmId !== null && !confirming) setConfirmId(null); }, [confirmId, confirming]);
  useEffect(() => { if (askId !== null && !asking) setAskId(null); }, [askId, asking]);

  const fail = (error: unknown) => flash(describeError(error));
  const upsert = (next: Session) => useSessions.getState().upsert(next);
  const sleep = (id: string) => void api.sessionSleep(id).then(upsert, fail);

  const items: MenuItem[] = [];
  if (session) {
    const worktree = session.worktree;
    const local = session.host_id === "local";
    const remoteEditor = !!host && host.enabled && (host.kind === "docker" || hostRunning);
    const devHost = local ? { id: "local", kind: "local" as const } : host;
    if (worktree) items.push({ kind: "item", id: `editor:${session.id}`, label: t("titlebar.openVscode"), icon: "code", disabled: !local && !remoteEditor,
      onSelect: () => void (local ? api.openInEditor(worktree.path) : api.hostOpenVscode(session.host_id, worktree.path)).catch(fail) });
    for (const server of servers) items.push({ kind: "item", id: `port:${session.id}:${server.port}`, label: t("titlebar.openPort", { port: String(server.port) }), icon: "external-link",
      disabled: !devHost, onSelect: () => { if (devHost) void openDevServer(api, devHost, server.port).catch(fail); } });
    if (SLEEPS.includes(session.state)) items.push({ kind: "item", id: `sleep:${session.id}`, label: t("header.sleep"), icon: "moon", onSelect: () => {
      // S-TEAM-9: a lead with running workers asks about them, and that one question replaces the confirmation
      if (runningWorkers(useSessions.getState().byId, session.id).length > 0) setAskId(session.id);
      else if (confirmRunning && BUSY.includes(session.state)) setConfirmId(session.id);
      else sleep(session.id);
    } });
    if (session.mode === "chat" && session.agent !== "blank" && session.state === "waiting_input") {
      items.push({ kind: "item", label: t("titlebar.compactContext"), icon: "layers",
        onSelect: () => void api.sessionCompact(session.id).catch(fail) });
    }
  }

  const confirmFor = confirming ? confirmId : null;
  const askFor = asking ? askId : null;
  const dialogs = <>
    {confirmFor !== null ? <SleepConfirm onClose={() => setConfirmId(null)} onConfirm={() => sleep(confirmFor)} /> : null}
    {askFor !== null ? <StopLeadDialog n={workers} onClose={() => setAskId(null)} onChoose={stopWorkers => {
      void sleepLead(api, askFor, stopWorkers).then(upsert, fail);
    }} /> : null}
  </>;
  return { items, dialogs };
}
