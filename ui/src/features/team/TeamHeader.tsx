import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useId, useRef, useState } from "react";
import type { TeamView } from "../../bindings/TeamView";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { LimitsEditor } from "../hosts/Watchdog";
import { useTeam } from "../../state/team";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { composing, useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";

/** How long the stop button stays armed (ms). */
const ARM_MS = 5000;

/**
 * What the lead's meeting shows above its chat: how many workers run of the limit, the token budget,
 * why the team is paused, and "stop the whole team". Stopping asks twice (a slip must not end every worker): the first
 * press arms the button, the second within 5 s stops. Anything else (Esc, leaving the button or the window, the time) disarms.
 */
export function TeamHeader({ view }: { view: TeamView }) {
  const t = useT();
  const api = useApi();
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const calling = useRef(false);
  const lead = useSessions(s => s.byId[view.lead_id]);
  const idle = view.running === 0 && view.queued.length === 0 && view.spawn_requests.length === 0;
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
      .then(n => flash(t("team.stoppedAll", { n })), e => flash(describeError(e)))
      .finally(() => { calling.current = false; setBusy(false); });
  };
  return <div className="team-header">
    <div className="team-header-content">
      <span className="team-limit">
        {t("team.limitNoBudget", { running: view.running, limit: view.per_session_limit })}
      </span>
      <TeamBudget key={view.lead_id} view={view} />
      {/* An empty live region announces a later change. */}
      <span className={`team-paused${view.paused ? "" : " sr-only"}`} role="status">{view.paused && <>
        <span>{t("notice.team_budget_paused")}</span>{" · "}<span>{t("team.budgetResume")}</span>
      </>}</span>
      <LimitsEditor key={`limits-${view.lead_id}`} label={t("ub23.limits.team")} limits={lead?.team_limits}
        onSave={l => api.teamSetLimits(view.lead_id, l).then(s => useSessions.getState().upsert(s))} />
    </div>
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

function TeamBudget({ view }: { view: TeamView }) {
  const t = useT();
  const language = useUi(s => s.language);
  const api = useApi();
  const globalBudget = useSettings(s => s.settings?.team.token_budget) ?? (view.budget_custom ? undefined : view.token_budget);
  const [draft, setDraft] = useState<string | null>(null);
  const [followDefault, setFollowDefault] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  const savingRef = useRef(false);
  const editButton = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);
  const fieldId = useId();
  const hintId = useId();
  const invalidId = useId();
  const editing = draft !== null;
  const exact = (n: number) => t("team.budgetNumber", { count: n });
  const digits = draft?.replaceAll(language === "vi" ? "." : ",", "") ?? "";
  const value = Number(digits);
  const invalid = !followDefault && (!/^\d+$/.test(digits) || !Number.isSafeInteger(value)
    || (draft !== digits && draft !== exact(value)));
  const count = (n: number, precision = 1) => n >= 1_000_000
    ? t("team.budgetMillions", { count: new Intl.NumberFormat(locales[language], {
      maximumFractionDigits: precision,
    }).format(n / 1_000_000) })
    : exact(n);
  const { tokens_used: used, token_budget: budget } = view;
  let usedText = count(used);
  let budgetText = count(budget);
  if (budget > 0 && used < budget) {
    for (let precision = 2; usedText === budgetText && precision <= 6; precision++) {
      usedText = count(used, precision);
      budgetText = count(budget, precision);
    }
    if (usedText === budgetText) {
      usedText = exact(used);
      budgetText = exact(budget);
    }
  }
  const unlimited = t("team.budgetUnlimited");
  const pct = Math.floor(used * 100 / budget);
  const usage = budget === 0 ? t("team.budgetNoLimit", { unlimited }) : t("team.budgetUsage", {
    used: usedText, budget: budgetText, n: budget, pct: used < budget ? Math.min(pct, 99) : pct,
  });
  const defaultLabel = globalBudget === undefined ? t("team.budgetDefault")
    : globalBudget === 0 ? t("team.budgetDefaultUnlimited", { unlimited })
    : t("team.budgetDefaultAmount", { amount: count(globalBudget), n: globalBudget });

  useEffect(() => {
    if (!editing && restoreFocus.current) {
      restoreFocus.current = false;
      editButton.current?.focus();
    }
  }, [editing]);

  const close = () => {
    restoreFocus.current = true;
    setDraft(null);
    setError(null);
  };
  const save = async () => {
    if (invalid || savingRef.current) return;
    savingRef.current = true;
    setSaving(true);
    setError(null);
    const before = useTeam.getState().byLead[view.lead_id];
    try {
      const updated = await api.teamBudgetSet(view.lead_id, followDefault ? null : value);
      // An event may already have supplied a newer snapshot while this call was in flight.
      if (useTeam.getState().byLead[view.lead_id] === before) useTeam.getState().set(updated);
      close();
    } catch (e) {
      setError(describeError(e));
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  };

  return <>
    <span className="team-limit">{usage}</span>
    {editing ? <div className="team-budget-editor" data-local-escape onKeyDown={e => {
      if (e.defaultPrevented) return;
      if (e.key === "Escape") {
        if (composing(e)) return;
        e.preventDefault();
        e.stopPropagation();
        if (!savingRef.current) close();
        return;
      }
      if (e.key !== "Enter") return;
      if (composing(e)) {
        if (e.target instanceof HTMLButtonElement) e.preventDefault();
        return;
      }
      if (e.target instanceof HTMLButtonElement) return;
      e.preventDefault();
      void save();
    }}>
      <label>
        <input type="checkbox" className="checkbox" checked={followDefault} disabled={saving} autoFocus={followDefault}
          onChange={e => { setFollowDefault(e.target.checked); setError(null); }} />{" "}
        {defaultLabel}
      </label>
      {!followDefault && <div className="team-budget-manual">
        <label htmlFor={fieldId}>{t("team.budgetInput")}</label>
        <input id={fieldId} type="text" inputMode="decimal" className="input input-compact"
          aria-invalid={invalid || undefined} aria-describedby={invalid ? `${hintId} ${invalidId}` : hintId}
          value={draft} readOnly={saving} autoFocus
          onChange={e => { setDraft(e.target.value); setError(null); }} />
        <span id={hintId} className="team-budget-hint">{t("team.budgetZeroHint")}</span>
        {invalid && <span id={invalidId}>{t("team.budgetInvalid")}</span>}
      </div>}
      <button type="button" className="btn btn-sm" disabled={invalid || saving} onClick={() => void save()}>{t("common.save")}</button>
      <button type="button" className="btn btn-outline btn-sm" disabled={saving} onClick={close}>{t("common.cancel")}</button>
      {error && <div role="alert" className="team-paused"><ErrorMessage error={error} /></div>}
    </div> : <button type="button" ref={editButton} className="btn btn-outline btn-sm" onClick={() => {
      setFollowDefault(!view.budget_custom);
      setDraft(exact(view.token_budget));
    }}>{t("team.budgetEdit")}</button>}
  </>;
}
