import { useEffect, useState } from "react";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import "./permission.css";

/** `m:ss` for a time left in milliseconds. A second that has started still counts, and the time never goes below zero. */
export function formatCountdown(msLeft: number): string {
  const seconds = Math.max(0, Math.ceil(msLeft / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** What the tool was asked to do, as the card shows it: a shell command as it is, any other input as indented JSON. */
function inputText(input: unknown): string {
  const command = typeof input === "object" && input !== null ? (input as { command?: unknown }).command : undefined;
  return typeof command === "string" ? command : (JSON.stringify(input, null, 2) ?? "");
}

type Asked = Extract<AgentEvent, { type: "permission_requested" }>;
type Answer = Extract<AgentEvent, { type: "permission_resolved" }>;

/** Claude's `ExitPlanMode` asks for approval of a plan: the card shows the plan whole and says so in its own words (S-CH-11). */
const PLAN_TOOL = "ExitPlanMode";
function planOf(tool: string, input: unknown): string | null {
  const plan = tool === PLAN_TOOL && typeof input === "object" && input !== null ? (input as { plan?: unknown }).plan : undefined;
  return typeof plan === "string" ? plan : null;
}

/** The reason a decision carries (a deny can; the protocol gives an allow none, but a transcript may hold one). */
function reasonOf(decision: PermissionDecision): string | null {
  const reason = (decision as { reason?: unknown }).reason;
  return typeof reason === "string" && reason.trim() !== "" ? reason : null;
}

/** A request that was answered, in one line: who answered ("Allowed by you"), the tool, and the reason the user gave. */
function Answered(props: { request: Asked; asked: string; resolved: Answer }) {
  const t = useT();
  const { request, resolved } = props;
  const reason = reasonOf(resolved.decision);
  // an answer the core gave itself says why in its own words: the deadline passed, or the turn was stopped
  const plan = planOf(request.tool, request.input) !== null;
  const label = !resolved.auto
    ? t(resolved.decision.type !== "deny" ? (plan ? "plan.approved" : "perm.allowed") : plan ? "plan.revised" : "perm.denied")
    : reason === "stopped"
      ? t("perm.stopped")
      : t("perm.auto_denied", { min: Math.round((Date.parse(request.deadline) - Date.parse(props.asked)) / 60_000) });
  const shown = resolved.auto ? null : reason;
  const look = resolved.decision.type !== "deny" ? "ok" : "no";
  return (
    <div className={`tr-sys ${look}`}>
      <span>
        <Icon name={look === "ok" ? "check" : "x"} size={12} />
        {`${label} · ${request.tool}${shown ? ` · “${shown}”` : ""}`}
      </span>
    </div>
  );
}

/**
 * A permission request of the agent (S-CH-7). While nobody has answered it is a card: what the tool wants to do, a reason
 * to send with a refusal, Allow and Deny (keys A and D, see `ChatView`, which also lends it the cursor when the empty
 * message box had it), and the time left before the core refuses on its own (it only shows the clock: the core decides).
 * Once answered it is one line.
 */
export function PermissionCard(props: { sessionId: string; request: TranscriptItem; resolved?: TranscriptItem }) {
  const { sessionId, request, resolved } = props;
  const t = useT();
  const api = useApi();
  const agent = useSessions(s => s.byId[sessionId]?.agent);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const ask = request.event;
  const waiting = resolved === undefined;

  useEffect(() => {
    if (!waiting) return;
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, [waiting]);

  if (ask.type !== "permission_requested") return null;
  if (resolved) return resolved.event.type === "permission_resolved" ? <Answered request={ask} asked={request.at} resolved={resolved.event} /> : null;

  const plan = planOf(ask.tool, ask.input);
  const agentName = t(`agent.${agent ?? "claude"}`);
  const answer = (decision: PermissionDecision) => {
    setBusy(true);
    api
      .sessionPermission(sessionId, ask.request_id, decision)
      .catch(e => flash(errorText(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="permcard" role="group" tabIndex={-1} data-request-id={ask.request_id} aria-label={plan !== null ? t("plan.needs", { agent: agentName }) : t("perm.needs", { agent: agentName, tool: ask.tool })}>
      <div className="ph">
        <Icon name="alert" size={16} />
        <b>{plan !== null ? t("plan.needs", { agent: agentName }) : t("perm.needs", { agent: agentName, tool: ask.tool })}</b>
      </div>
      <pre className={plan !== null ? "plan" : undefined}>{plan ?? inputText(ask.input)}</pre>
      <input className="input input-compact preason" aria-label={plan !== null ? t("plan.reason") : t("perm.reason")} placeholder={plan !== null ? t("plan.reason") : t("perm.reason")} value={reason} onChange={e => setReason(e.target.value)} />
      <div className="acts">
        <button type="button" className="btn btn-default btn-sm" disabled={busy} onClick={() => answer({ type: "allow" })}>
          {plan !== null ? t("plan.approve") : t("perm.allow")}
          <kbd className="kbd">A</kbd>
        </button>
        {(ask.choices ?? []).filter(d => d.type === "allow_always" || d.type === "allow_for_session" || d.type === "allow_with_execpolicy").map(d => (
          <button key={d.type} type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={() => answer(d)}>{t(`perm.${d.type}`)}</button>
        ))}
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => answer({ type: "deny", reason: reason.trim() === "" ? null : reason.trim() })}>
          {plan !== null ? t("plan.revise") : t("perm.deny")}
          <kbd className="kbd">D</kbd>
        </button>
        <span className="pcd" role="timer">
          {t("perm.countdown", { mmss: formatCountdown(Date.parse(ask.deadline) - now) })}
        </span>
      </div>
    </div>
  );
}
