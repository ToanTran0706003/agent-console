import { useEffect, useRef, useState } from "react";
import type { TeamView } from "../../bindings/TeamView";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { composing, useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";

/** How long the stop button stays armed (ms). */
const ARM_MS = 5000;

/**
 * What the lead's meeting shows above its chat: how many workers run of the limit (and the token budget used, when there is
 * one), why the team is paused, and "stop the whole team". Stopping asks twice (a slip must not end every worker): the first
 * press arms the button, the second within 5 s stops. Anything else (Esc, leaving the button or the window, the time) disarms.
 */
export function TeamHeader({ view }: { view: TeamView }) {
  const t = useT();
  const api = useApi();
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const calling = useRef(false);
  const idle = view.running === 0 && view.queued.length === 0 && view.spawn_requests.length === 0;
  const pct = view.token_budget > 0 ? Math.floor(view.tokens_used * 100 / view.token_budget) : null;
  const label = armed ? t("team.stopArm") : t("team.stopAll");

  useEffect(() => {
    if (!armed) return;
    const disarm = () => setArmed(false);
    const timer = setTimeout(disarm, ARM_MS);
    window.addEventListener("blur", disarm);
    return () => { clearTimeout(timer); window.removeEventListener("blur", disarm); };
  }, [armed]);
  // Nothing left to stop (the team ended meanwhile): an armed button would promise a stop that has no target.
  useEffect(() => { if (idle) setArmed(false); }, [idle]);
  // Esc beats the running lead's own "stop" hotkey: it only takes the arming back, it stops nothing.
  useHotkey("escape", () => setArmed(false), { priority: true, enabled: armed, allowInInput: true });

  const press = () => {
    if (idle || calling.current) return;
    if (!armed) { setArmed(true); return; }
    setArmed(false);
    calling.current = true;
    setBusy(true);
    api.teamStopAll(view.lead_id)
      .then(n => flash(t("team.stoppedAll", { n })), e => flash(errorText(e)))
      .finally(() => { calling.current = false; setBusy(false); });
  };
  return <div className="team-header">
    <span className="team-limit">
      {pct === null ? t("team.limitNoBudget", { running: view.running, limit: view.per_session_limit })
        : t("team.limit", { running: view.running, limit: view.per_session_limit, pct })}
    </span>
    {/* always there (an empty live region is how a change gets announced); out of sight while nothing is paused */}
    <span className={`team-paused${view.paused ? "" : " sr-only"}`} role="status">{view.paused ? t("notice.team_budget_paused") : null}</span>
    <button type="button" className={`btn btn-outline btn-sm team-stop${armed ? " team-stop-armed" : ""}`}
      aria-disabled={idle || busy || undefined} onClick={press} onBlur={() => setArmed(false)}
      onKeyDown={e => {
        if (composing(e)) return;
        // A held Enter or Space repeats the click: the second press of a held key must never be the confirmation.
        if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
      }}>
      <Icon name="stop" size={14} />
      <span className="team-stop-label">
        <span aria-hidden="true" className="team-stop-sizer">{t("team.stopAll")}</span>
        <span aria-hidden="true" className="team-stop-sizer">{t("team.stopArm")}</span>
        <span>{label}</span>
      </span>
    </button>
    <span className="sr-only" aria-live="polite">{armed ? t("team.stopArm") : ""}</span>
  </div>;
}
