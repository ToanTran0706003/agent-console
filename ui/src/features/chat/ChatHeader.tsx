import { useEffect, useRef, useState } from "react";
import type { Session } from "../../bindings/Session";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { BUSY, SleepConfirm } from "../sidebar/SleepConfirm";
import { CAN_SLEEP, runningWorkers } from "../sidebar/SessionMenu";
import { StopLeadDialog, sleepLead } from "../team/StopLeadDialog";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useHosts } from "../../state/hosts";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { openDevServer, useHostDevServers } from "../../state/devservers";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { Menu } from "../../ui/Menu";
import { useMonitor } from "../../state/monitor";
import { needsYou, stateKey, statusVisual } from "../sidebar/status";
import { StateGlyph } from "../../ui/StateGlyph";
import "./chat.css";

function NeedWait({ since }: { since: string }) {
  const t = useT();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [since]);
  // shortcut: metadata edits restart the wait; add needs_since in apply_state_input when an exact wait is needed.
  const seconds = Math.max(0, Math.floor((now - Date.parse(since)) / 1000) || 0);
  const tail = String(seconds % 60).padStart(2, "0");
  const time = seconds >= 3600
    ? `${Math.floor(seconds / 3600)}:${String(Math.floor(seconds / 60) % 60).padStart(2, "0")}:${tail}`
    : `${Math.floor(seconds / 60)}:${tail}`;
  return <span role="timer" aria-live="off">{t("look09.waited", { time })}</span>;
}

/**
 * The shared Chat/Terminal header (S-VI-10): state, title, agent/model, editor and dev-server actions, Sleep or Wake,
 * and the Details toggle. The metadata tooltip retains the host, folder, branch and base. Stopping a running turn stays
 * in the message box (S-CH-5).
 */
export function ChatHeader(props: { session: Session }) {
  const { session: s } = props;
  const t = useT();
  const api = useApi();
  const hosts = useHosts(x => x.hosts);
  const host = hosts.find(h => h.id === s.host_id);
  const hostRunning = useMonitor(x => x.snapshots[s.host_id]?.state === "running");
  const remoteEditor = !!host && host.enabled && (host.kind === "docker" || hostRunning);
  const [wide, setWide] = useState(() => window.innerWidth >= 1280);
  const [portsAnchor, setPortsAnchor] = useState<HTMLButtonElement | null>(null);
  useEffect(() => {
    const resize = () => { setWide(window.innerWidth >= 1280); setPortsAnchor(null); };
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  useEffect(() => setPortsAnchor(null), [s.id]);
  const hostLabel = s.host_id !== "local" ? host ? hosts.some(h => h.id !== host.id && h.name === host.name) ? `${host.name} · ${host.id}` : host.name : s.host_id : null;
  const [pendingReconnects, setPendingReconnects] = useState<Set<string>>(() => new Set());
  const reconnectingRef = useRef(new Set<string>());
  const reconnecting = pendingReconnects.has(s.id);
  const detailsOpen = useUi(u => u.detailsOpen);
  const setDetailsOpen = useUi(u => u.setDetailsOpen);
  const confirmRunning = useSettings(x => x.settings?.general.confirm_close_running) ?? SETTINGS_BLOCK_DEFAULTS.general.confirm_close_running;
  const [confirmSleep, setConfirmSleep] = useState<Session | null>(null);
  const [askWorkers, setAskWorkers] = useState(false);
  const workers = useSessions(x => runningWorkers(x.byId, s.id).length);
  const confirmedSession = useSessions(x => confirmSleep ? x.byId[confirmSleep.id] : undefined)
    ?? (confirmSleep?.id === s.id ? s : confirmSleep);
  useEffect(() => {
    if (confirmedSession && !CAN_SLEEP.includes(confirmedSession.state)) setConfirmSleep(null);
  }, [confirmedSession]);
  const worktree = s.worktree;
  const servers = useHostDevServers(s.host_id).filter(server => server.sessionId === s.id);
  const inlineCount = wide ? 2 : 1;
  const extraCount = Math.max(0, servers.length - inlineCount);
  const devHost = s.host_id === "local" ? { id: "local", kind: "local" as const } : host;
  const fail = (error: unknown) => flash(describeError(error));
  const meta = `${t(`agent.${s.agent}`)} · ${s.model ?? t("controls.modelDefault")}`;
  const context = `${hostLabel ? `${hostLabel} · ` : ""}${meta} · ${s.cwd}${worktree ? ` · ${worktree.branch} · ${t("chat.from", { base: worktree.base_ref })}` : ""}`;
  // a running agent can be put to sleep; one that is not running (asleep, exited, failed) can be woken. Starting and done offer neither.
  const sleeps = s.state === "working" || s.state === "needs_permission" || s.state === "waiting_input";
  // the question about the workers goes with the Sleep button: once that is gone, so is the question
  useEffect(() => { if (!sleeps) setAskWorkers(false); }, [sleeps]);
  const wakes = s.state === "sleeping" || s.state === "exited" || s.state === "error";
  const restLabel = sleeps ? "header.sleep" : s.state === "sleeping" ? "header.wake" : "a2a.restart";
  const rest = () =>
    (sleeps ? api.sessionSleep(s.id) : api.sessionWake(s.id)).then(
      session => useSessions.getState().upsert(session),
      e => flash(describeError(e)),
    );

  return (
    <header className="ch">
      <div className="chi">
        <div className="ct">
          <Tooltip content={t(stateKey(s.state))}>
          <span className={`ch-state ${statusVisual(s)}`}>
            <StateGlyph visual={statusVisual(s)} size={12} />
            <span className="sr-only">{t(stateKey(s.state))}</span>
          </span>
          </Tooltip>
          <Tooltip content={s.title}><h1 className="th">
            {s.title}
          </h1></Tooltip>
        </div>
        <Tooltip content={context}>
        <div className="cst" aria-label={context}>
          {hostLabel && <span className="agpill" title={s.host_id}>{hostLabel}</span>}
          <span>{meta}</span>
        </div>
        </Tooltip>
      </div>
      {needsYou(s) ? <div className="ch-need">
        <span role="status"><StateGlyph visual="attention" size={12} />{t("look09.needs")}</span>
        <span aria-hidden="true">·</span><NeedWait since={s.updated_at} />
      </div> : null}
      {worktree ? <Tooltip content={t("look09.vscode")}>
        <button type="button" className="btn btn-ghost btn-sm ch-details ch-code" aria-label={t("look09.vscode")}
          disabled={s.host_id !== "local" && !remoteEditor}
          onClick={() => void (s.host_id === "local" ? api.openInEditor(worktree.path) : api.hostOpenVscode(s.host_id, worktree.path)).catch(fail)}>
          <Icon name="code" size={16} /><span className="ch-code-label">{t("look09.vscode")}</span>
        </button>
      </Tooltip> : null}
      {servers.slice(0, inlineCount).map(server => <button key={server.port} type="button" className="btn btn-ghost btn-sm ch-details ch-dev"
        aria-label={t("op17.openPort", { port: String(server.port) })} disabled={!devHost}
        onClick={() => { if (devHost) void openDevServer(api, devHost, server.port).catch(fail); }}>
        :{server.port}<Icon name="external-link" size={12} />
      </button>)}
      {extraCount > 0 ? <button type="button" className="btn btn-ghost btn-sm ch-details"
        aria-label={t("look09.morePorts", { count: String(extraCount) })} aria-haspopup="menu" aria-expanded={!!portsAnchor}
        onClick={event => setPortsAnchor(portsAnchor ? null : event.currentTarget)}>+{extraCount}</button> : null}
      {portsAnchor && extraCount > 0 ? <Menu anchor={portsAnchor} label={t("look09.morePorts", { count: String(extraCount) })}
        onClose={() => setPortsAnchor(null)} items={servers.map(server => ({ kind: "item", label: `:${server.port}`, disabled: !devHost,
          onSelect: () => { if (devHost) void openDevServer(api, devHost, server.port).catch(fail); } }))} /> : null}
      {/* While the terminal reconnects by itself, its card offers Thử ngay (S-UB-13). */}
      {s.state === "disconnected" && s.mode === "terminal" && s.host_id !== "local" && !s.reconnect && <button type="button" className="btn btn-ghost btn-sm ch-details" aria-label={t(reconnecting ? "vm22.reconnecting" : "vm22.reconnect")} disabled={reconnecting || !host?.enabled} aria-busy={reconnecting} onClick={() => {
        if (reconnectingRef.current.has(s.id)) return;
        reconnectingRef.current.add(s.id); setPendingReconnects(new Set(reconnectingRef.current));
        void api.sessionReconnect(s.id).catch(e => flash(describeError(e))).finally(() => { reconnectingRef.current.delete(s.id); setPendingReconnects(new Set(reconnectingRef.current)); });
      }}><Icon name="refresh" size={16} /><span className="ch-action-label">{t(reconnecting ? "vm22.reconnecting" : "vm22.reconnect")}</span></button>}
      {sleeps || wakes ? (
        <Tooltip content={t(restLabel)}>
        <button type="button" className="btn btn-ghost btn-sm ch-details" aria-label={t(restLabel)} onClick={() => {
          // S-TEAM-9: a lead with running workers asks about them, and that one question replaces the next
          if (sleeps && workers > 0) setAskWorkers(true);
          else if (sleeps && confirmRunning && BUSY.includes(s.state)) setConfirmSleep(s);
          else void rest();
        }}>
          <Icon name={sleeps ? "moon" : s.state === "sleeping" ? "play" : "refresh"} size={16} />
          <span className="ch-action-label">{t(restLabel)}</span>
        </button>
        </Tooltip>
      ) : null}
      <Tooltip content={t("chat.details")}>
      <button type="button" className={`btn btn-ghost btn-sm ch-details${detailsOpen ? " on" : ""}`} aria-label={t("chat.details")} aria-controls={detailsOpen ? "session-details" : undefined} aria-pressed={detailsOpen} onClick={() => setDetailsOpen(!detailsOpen)}>
        <Icon name="info" size={16} />
        <span className="ch-action-label">{t("chat.details")}</span>
      </button>
      </Tooltip>
      {confirmSleep && confirmedSession && CAN_SLEEP.includes(confirmedSession.state) ? <SleepConfirm onClose={() => setConfirmSleep(null)} onConfirm={() => {
        void api.sessionSleep(confirmSleep.id).then(session => useSessions.getState().upsert(session), e => flash(describeError(e)));
      }} /> : null}
      {askWorkers && sleeps ? <StopLeadDialog n={workers} onClose={() => setAskWorkers(false)} onChoose={stopWorkers => {
        void sleepLead(api, s.id, stopWorkers).then(session => useSessions.getState().upsert(session), e => flash(describeError(e)));
      }} /> : null}
    </header>
  );
}
