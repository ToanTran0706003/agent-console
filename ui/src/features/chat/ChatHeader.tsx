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
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { stateKey, statusVisual } from "../sidebar/status";
import { StateGlyph } from "../../ui/StateGlyph";
import "./chat.css";

/** The last folder of a path, for a session that has no branch to show. */
const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

/**
 * The top of the chat view (S-CH-1): title, the state with its colour and its word, the branch (the tooltip
 * names the worktree folder and where it was branched from), the agent when it is not the default, Sleep or Wake and the
 * Details toggle. No tabs: a session shows what it was created as (user decision 17/11/2026). Stopping the running turn is
 * the message box's (S-CH-5).
 */
export function ChatHeader(props: { session: Session }) {
  const { session: s } = props;
  const t = useT();
  const api = useApi();
  const hosts = useHosts(x => x.hosts);
  const host = hosts.find(h => h.id === s.host_id);
  const hostLabel = s.host_id !== "local" ? host ? hosts.some(h => h.id !== host.id && h.name === host.name) ? `${host.name} · ${host.id}` : host.name : s.host_id : null;
  const [pendingReconnects, setPendingReconnects] = useState<Set<string>>(() => new Set());
  const reconnectingRef = useRef(new Set<string>());
  const reconnecting = pendingReconnects.has(s.id);
  const detailsOpen = useUi(u => u.detailsOpen);
  const setDetailsOpen = useUi(u => u.setDetailsOpen);
  const defaultAgent = useSettings(x => x.settings?.default_agent) ?? "claude";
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
          <Tooltip content={s.title}><h1 className="th">
            {s.title}
          </h1></Tooltip>
          <span className={`ch-state ${statusVisual(s)}`}>
            <StateGlyph visual={statusVisual(s)} size={12} />
            {t(stateKey(s.state))}
          </span>
        </div>
        <div className="cst">
          {hostLabel && <span className="agpill" title={s.host_id}>{hostLabel}</span>}
          {worktree ? (
            <Tooltip content={`${s.cwd} · ${t("chat.from", { base: worktree.base_ref })}`}><span className="brpill" aria-label={`${worktree.branch} · ${s.cwd} · ${t("chat.from", { base: worktree.base_ref })}`}>
              <Icon name="branch" size={12} />
              <span>{worktree.branch}</span>
            </span></Tooltip>
          ) : (
            <Tooltip content={s.cwd}><span className="brpill" aria-label={s.cwd}>
              <Icon name="folder" size={12} />
              <span>{folderName(s.cwd)}</span>
            </span></Tooltip>
          )}
          {s.agent !== defaultAgent ? <span className="agpill">{t(`agent.${s.agent}`)}</span> : null}
        </div>
      </div>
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
