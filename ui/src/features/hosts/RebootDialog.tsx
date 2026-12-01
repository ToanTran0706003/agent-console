import { useEffect, useId, useRef, useState } from "react";
import { create } from "zustand";
import type { Host } from "../../bindings/Host";
import type { Maintenance } from "../../bindings/Maintenance";
import type { Phase } from "../../bindings/Phase";
import type { RebootCheck } from "../../bindings/RebootCheck";
import type { WaitMode } from "../../bindings/WaitMode";
import type { Api } from "../../ipc/api";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { ErrorMessage } from "../../ui/ErrorState";
import { Modal } from "../../ui/Modal";
import { BackupStep, type BackupStepHandle } from "../ops/BackupStep";

// S-UB-7, S-UB-8: the reboot of an SSH host, its follow, and the banner on that host's terminals.

const ACTIVE: Phase[] = ["waiting", "sending", "following"];
// The states whose tmux session a reboot cuts (the core's `confirmed_cut` count, hosts/reboot.rs).
const CUT_STATES = ["starting", "working", "needs_permission", "sleeping", "disconnected"];
const POLL_MS = 5000;
const isActive = (m: Maintenance | undefined): boolean => !!m && ACTIVE.includes(m.phase);

type Reboots = {
  byHost: Record<string, Maintenance>;
  /** When each status was read, for the local m:ss tick between two polls. */
  readAt: Record<string, number>;
  set: (hostId: string, m: Maintenance | null) => void;
  poll: (api: Api, hostId: string) => Promise<void>;
};
export const useReboots = create<Reboots>((set, get) => ({
  byHost: {}, readAt: {},
  set: (hostId, m) => set(s => {
    const byHost = { ...s.byHost };
    if (m) byHost[hostId] = m; else delete byHost[hostId];
    return { byHost, readAt: { ...s.readAt, [hostId]: Date.now() } };
  }),
  poll: async (api, hostId) => { get().set(hostId, await api.rebootStatus(hostId)); },
}));

const timers = new Map<string, ReturnType<typeof setInterval>>();
/** Reads the status every 5 s until the reboot ends; one follower per host, alive with the app like the core's follow. */
function follow(api: Api, hostId: string) {
  if (timers.has(hostId)) return;
  timers.set(hostId, setInterval(() => {
    void useReboots.getState().poll(api, hostId).catch(() => {}).then(() => {
      if (!isActive(useReboots.getState().byHost[hostId])) { clearInterval(timers.get(hostId)); timers.delete(hostId); }
    });
  }, POLL_MS));
}

/** A terminal on this host drops keystrokes while its reboot runs (the core refuses them too, T14). */
export function terminalInputBlocked(hostId: string): boolean {
  return isActive(useReboots.getState().byHost[hostId]);
}

function useSeconds(m: Maintenance | undefined, base: number | null | undefined): number | null {
  const readAt = useReboots(s => m ? s.readAt[m.hostId] : undefined);
  const [now, setNow] = useState(() => Date.now());
  const live = isActive(m);
  useEffect(() => {
    if (!live) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [live]);
  if (base == null) return null;
  return base + (live && readAt ? Math.max(0, Math.floor((now - readAt) / 1000)) : 0);
}
const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

export function RebootBanner({ hostId }: { hostId: string }) {
  const t = useT();
  const m = useReboots(s => s.byHost[hostId]);
  const seconds = useSeconds(m, m?.phase === "waiting" ? m.waitedS : m?.sinceSendS ?? 0);
  if (!m || !isActive(m)) return null;
  return <div className="term-reboot" role="status">
    <span>{t(m.phase === "waiting" ? "ub22.bannerWaiting" : "ub22.bannerRebooting", { time: clock(seconds ?? 0) })}</span>
  </div>;
}

const reasonKey = (reason: string) => ["ssh_only", "host_disabled", "sudo_needs_password", "permission_denied", "permission_unknown", "git_status_failed"].includes(reason)
  ? `ub22.reason.${reason}` : "ub22.reason.other";
const knownErrors = ["reboot_running", "reboot_confirmation_changed", "reboot_name_or_host_invalid", "reboot_refused", "reboot_mode_invalid", "reboot_already_sent", "reboot_lost_detection_failed"];
function rebootError(t: ReturnType<typeof useT>, e: unknown): DescribedError | string {
  const described = describeError(e);
  const token = knownErrors.find(k => described.detail.includes(k));
  return token ? t(`ub22.error.${token}`) : described;
}

export function RebootDialog({ host, onClose }: { host: Host; onClose: () => void }) {
  const api = useApi();
  const t = useT();
  const nameId = useId();
  const status = useReboots(s => s.byHost[host.id]);
  const sessions = useSessions(s => s.byId);
  const [following, setFollowing] = useState(() => isActive(useReboots.getState().byHost[host.id]));
  const [check, setCheck] = useState<RebootCheck | null>(null);
  const [checkError, setCheckError] = useState<DescribedError | string>("");
  const [reload, setReload] = useState(0);
  const [mode, setMode] = useState<"after" | "now">("after");
  const [maxWait, setMaxWait] = useState("30");
  const [typed, setTyped] = useState("");
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [backupReady, setBackupReady] = useState(false);
  const [error, setError] = useState<DescribedError | string>("");
  const backup = useRef<BackupStepHandle>(null);

  useEffect(() => {
    if (following) return;
    let live = true;
    setCheck(null); setCheckError("");
    void api.rebootCheck(host.id).then(c => { if (live) setCheck(c); }, e => { if (live) setCheckError(describeError(e)); });
    return () => { live = false; };
  }, [api, host.id, following, reload]);

  // ponytail: the cut count is read from the session list like the core's snapshot; a change between the read and the
  // send makes the core refuse (`reboot_confirmation_changed`) and the check is read again.
  const cut = (check?.sessions ?? []).filter(id => CUT_STATES.includes(sessions[id]?.state ?? "")).length;
  const wait = Number(maxWait);
  const waitValid = Number.isInteger(wait) && wait >= 1 && wait <= 240;
  const nameOk = typed.trim() === host.name;

  async function start(waitMode: WaitMode) {
    setBusy(true); setError("");
    const run = async () => {
      const m = await api.rebootStart(host.id, typed.trim() || host.name, waitMode);
      useReboots.getState().set(host.id, m);
      setFollowing(true);
      follow(api, host.id);
    };
    try {
      if (backup.current) await backup.current.execute(run); else await run();
    } catch (e) {
      setError(rebootError(t, e));
      if (describeError(e).detail.includes("reboot_confirmation_changed")) { setArmed(false); setReload(n => n + 1); }
    } finally { setBusy(false); }
  }
  function submit() {
    if (!check?.allowed || !nameOk || busy || !backupReady) return;
    if (mode === "now") {
      if (!armed) { setArmed(true); return; }
      void start({ Now: { confirmed_cut: cut } });
    } else if (waitValid) void start({ AfterTurns: { max_wait_min: wait } });
  }
  async function cancel() {
    setError("");
    try { await api.rebootCancel(host.id); await useReboots.getState().poll(api, host.id); }
    catch (e) { setError(rebootError(t, e)); }
  }
  // After the max wait the core asks again: wait as long once more, or cut now (two presses).
  async function restart(waitMode: WaitMode) {
    setError("");
    try {
      await api.rebootCancel(host.id);
      const m = await api.rebootStart(host.id, host.name, waitMode);
      useReboots.getState().set(host.id, m); setArmed(false); follow(api, host.id);
    } catch (e) { setError(rebootError(t, e)); }
  }

  const title = t("ub22.title", { name: host.name });
  if (following && status) {
    const seconds = status.phase === "waiting" ? status.waitedS : status.sinceSendS;
    const askMinutes = "AfterTurns" in status.mode ? status.mode.AfterTurns.max_wait_min : 0;
    return <Modal title={title} onClose={onClose} closeLabel={t("ub22.close")} size="form">
      <FollowLine m={status} seconds={seconds} />
      {status.phase === "waiting" && status.askedAgain && <div role="alert">
        <p>{t("ub22.askAgain", { minutes: askMinutes, n: status.working.length })}</p>
        <div className="modal-footer">
          <button type="button" className="btn btn-outline btn-sm" onClick={() => void restart({ AfterTurns: { max_wait_min: askMinutes || 30 } })}>{t("ub22.waitMore")}</button>
          <button type="button" className="btn btn-destructive btn-sm" onClick={() => {
            if (!armed) { setArmed(true); return; }
            void restart({ Now: { confirmed_cut: status.working.length } });
          }}>{armed ? t("ub22.nowConfirm", { n: status.working.length }) : t("ub22.now")}</button>
        </div>
      </div>}
      {error && <div className="modal-error" role="alert"><ErrorMessage error={error} /></div>}
      {status.error && <p className="modal-error" role="alert">{t(knownErrors.includes(status.error) ? `ub22.error.${status.error}` : "ub22.reason.other")}</p>}
      <div className="modal-footer">
        {isActive(status) && !status.error && <button type="button" className="btn btn-outline" onClick={() => void cancel()}>{t("ub22.cancelReboot")}</button>}
        {status.phase === "back" && <button type="button" className="btn btn-primary" onClick={onClose}>{t("ub22.toRestore")}</button>}
        {!isActive(status) && status.phase !== "back" && <button type="button" className="btn btn-outline" onClick={onClose}>{t("ub22.close")}</button>}
      </div>
    </Modal>;
  }

  return <Modal title={title} onClose={() => { if (backup.current?.requestClose() ?? true) onClose(); }} closeLabel={t("ub22.close")} size="form">
    {checkError ? <div className="modal-error" role="alert"><ErrorMessage error={checkError} /></div> : !check ? <p>{t("ub22.checking")}</p> : <>
      <dl className="reboot-check">
        <dt>{t("ub22.sessions")}</dt><dd>{t("ub22.sessionsValue", { n: check.sessions.length, working: check.working.length })}</dd>
        <dt>{t("ub22.tmux")}</dt><dd>{check.liveTmux}</dd>
        <dt>{t("ub22.dirty")}</dt><dd>{check.dirty.filter(d => d.uncommitted > 0).length}</dd>
        <dt>{t("ub22.notOnRemote")}</dt><dd>{check.dirty.filter(d => (d.notOnRemote ?? 0) > 0).length}</dd>
        <dt>{t("ub22.rebootRequired")}</dt><dd>{check.rebootRequired === null ? "—" : t(check.rebootRequired ? "ub22.yes" : "ub22.no")}</dd>
        <dt>{t("ub22.updates")}</dt><dd>{check.updates === null ? "—" : t("ub22.updatesValue", { n: check.updates, security: check.securityUpdates ?? "—" })}</dd>
      </dl>
      {!check.allowed ? <div role="alert">
        <p>{t(reasonKey(check.reason ?? ""))}</p>
        {check.permission === "sudo_needs_password" && check.sudoersHint && <>
          <p>{t("ub22.sudoersHint")}</p>
          <code className="reboot-hint">{check.sudoersHint}</code>
          <button type="button" className="btn btn-outline btn-sm" onClick={() => void navigator.clipboard.writeText(check.sudoersHint!).catch(() => {})}>{t("ub22.copy")}</button>
        </>}
      </div> : <form className="reboot-form" onSubmit={e => { e.preventDefault(); submit(); }}>
        <BackupStep ref={backup} hostId={host.id} action="reboot" onPlan={() => setBackupReady(true)} />
        <fieldset className="reboot-mode">
          <legend>{t("ub22.when")}</legend>
          <label><input type="radio" name="reboot-mode" checked={mode === "after"} onChange={() => { setMode("after"); setArmed(false); }} /> {t("ub22.afterTurns")}</label>
          {mode === "after" && <label className="reboot-wait">{t("ub22.maxWait")} <input className="input input-compact" type="number" min={1} max={240} value={maxWait} aria-invalid={!waitValid} onChange={e => setMaxWait(e.target.value)} /></label>}
          <label><input type="radio" name="reboot-mode" checked={mode === "now"} onChange={() => setMode("now")} /> {t("ub22.now")}</label>
        </fieldset>
        <div className="reboot-name">
          <label htmlFor={nameId}>{t("ub22.typeName", { name: host.name })}</label>
          <input id={nameId} className="input" autoComplete="off" spellCheck={false} value={typed} onChange={e => { setTyped(e.target.value); setArmed(false); }} />
        </div>
        {error && <div className="modal-error" role="alert"><ErrorMessage error={error} /></div>}
        <div className="modal-footer">
          <button type="button" className="btn btn-outline" onClick={() => { if (backup.current?.requestClose() ?? true) onClose(); }}>{t("ub22.cancel")}</button>
          <button type="submit" className="btn btn-destructive" disabled={!nameOk || busy || !backupReady || (mode === "after" && !waitValid)} aria-busy={busy}>
            {armed ? t(cut ? "ub22.nowConfirm" : "ub22.nowConfirmNone", { n: cut }) : t("ub22.submit")}
          </button>
        </div>
      </form>}
    </>}
  </Modal>;
}

function FollowLine({ m, seconds }: { m: Maintenance; seconds: number | null }) {
  const t = useT();
  const live = useSeconds(m, seconds);
  const time = clock(live ?? 0);
  const key = m.phase === "waiting" && m.working.length === 0 ? "ub22.phase.preparing" : `ub22.phase.${m.phase}`;
  return <p role="status" aria-live="polite">{t(key, { time, n: m.working.length })}</p>;
}
