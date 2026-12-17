import { useEffect, useLayoutEffect, useMemo, useRef, useState, type JSX } from "react";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { DeadlineError } from "../../ipc/deadline";
import { RequestCardSections, type RequestCardPlacement } from "../../next/RequestCardSections";
import { useSessions } from "../../state/sessions";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { useRequestCaret, useRequestDraft } from "./requestDraft";
import "./permission.css";

/** `m:ss` for a time left in milliseconds. A second that has started still counts, and the time never goes below zero. */
export function formatCountdown(msLeft: number): string {
  const seconds = Math.max(0, Math.ceil(msLeft / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export const PERM_INPUT_HEAD = 4_000;

export function Countdown({ deadline, startedAt, labelKey }: { deadline: string; startedAt?: string; labelKey: "perm.countdown" | "ask.countdown" }): JSX.Element {
  const t = useT();
  const [now, setNow] = useState(() => Date.now());
  const mountedAt = useRef(now);
  useEffect(() => {
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [deadline]);
  const end = Date.parse(deadline);
  const start = Date.parse(startedAt ?? "");
  const total = Math.max(1, end - (Number.isFinite(start) ? start : mountedAt.current));
  const fraction = Number.isFinite(end) ? Math.max(0, Math.min(1, (end - now) / total)) : 0;
  return <span className="pcd" role="timer">
    {t(labelKey, { mmss: formatCountdown(end - now) })}
    <span className="pcd-track" aria-hidden="true"><svg className="pcd-fill" viewBox="0 0 100 3" preserveAspectRatio="none"><rect width={fraction * 100} height="3" /></svg></span>
  </span>;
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
  const label = resolved.app_closed ? t("request.app_closed") : !resolved.auto
    ? t(resolved.decision.type !== "deny" ? (plan ? "plan.approved" : "perm.allowed") : plan ? "plan.revised" : "perm.denied")
    : reason === "stopped"
      ? t("perm.stopped")
      : t("perm.auto_denied", { min: Math.round((Date.parse(request.deadline) - Date.parse(props.asked)) / 60_000) });
  const shown = resolved.auto ? null : reason;
  // closed by a restart: neither granted nor refused, so neutral
  const look = resolved.app_closed ? "closed" : resolved.decision.type !== "deny" ? "ok" : "no";
  const command = request.input && typeof request.input === "object" ? (request.input as { command?: unknown }).command : undefined;
  return (
    <div className={`tr-sys ${look}`}>
      <span>
        <StateGlyph visual={look === "closed" ? "idle" : look === "ok" ? "done" : "fail"} />
        <span className="request-answer-label" title={`${label} · ${request.tool}${shown ? ` · “${shown}”` : ""}`}>
          {`${label} · ${request.tool}${shown ? ` · “${shown}”` : ""}`}
        </span>
        {typeof command === "string" ? <> · <code title={command}>{command}</code></> : null}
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
export function PermissionCard(props: RequestCardPlacement & { sessionId: string; request: TranscriptItem; resolved?: TranscriptItem }) {
  const { sessionId, request, resolved, dockToggle, inHistory } = props;
  const t = useT();
  const api = useApi();
  const agent = useSessions(s => s.byId[sessionId]?.agent);
  const { entry, draft: { reason, busy } } = useRequestDraft(sessionId, request, resolved === undefined);
  const reasonRef = useRequestCaret(entry);
  const restoreFocus = useRef<HTMLButtonElement | null>(null);
  const [risk, setRisk] = useState<{ key: string; risky: boolean }>();
  const [armed, setArmed] = useState<{ key: string; type: PermissionDecision["type"]; until: number }>();
  const [expanded, setExpanded] = useState<string>();
  const ask = request.event;
  const waiting = resolved === undefined;
  const requestId = ask.type === "permission_requested" ? ask.request_id : undefined;
  const key = useMemo(() => JSON.stringify([sessionId, requestId]), [sessionId, requestId]);
  const shownInput = useMemo(() => {
    if (ask.type !== "permission_requested") return { full: "", head: "", count: 0 };
    const plan = planOf(ask.tool, ask.input);
    const full = plan ?? inputText(ask.input);
    const command = typeof ask.input === "object" && ask.input !== null && typeof (ask.input as { command?: unknown }).command === "string";
    if (plan !== null || command) return { full, head: full, count: 0 };
    const characters = Array.from(full);
    return { full, head: characters.slice(0, PERM_INPUT_HEAD).join(""), count: characters.length };
  }, [ask]);
  // Until a peek matches this request, require two presses as for a risky request. A missing/stale peek cannot bypass confirmation.
  const risky = risk?.key === key ? risk.risky : true;
  const armedType = armed?.key === key ? armed.type : undefined;

  useLayoutEffect(() => {
    if (busy) return;
    const button = restoreFocus.current;
    restoreFocus.current = null;
    if (button?.isConnected && button.ownerDocument.activeElement === button.ownerDocument.body) button.focus({ preventScroll: true });
  }, [busy]);

  useEffect(() => {
    if (!waiting || requestId === undefined) return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = (attempt: number) => {
      void api.sessionPeek(sessionId).then(peek => {
        if (cancelled) return;
        if (peek.pending_permission?.request_id === requestId) setRisk({ key, risky: peek.pending_permission.risky });
        // The transcript can reach the UI before the core publishes this pending request.
        else if (attempt < 3) timer = setTimeout(() => read(attempt + 1), 300);
      }, () => {});
    };
    read(1);
    return () => { cancelled = true; clearTimeout(timer); };
  }, [api, sessionId, requestId, key, waiting]);

  useEffect(() => {
    if (!armed) return;
    const disarm = () => setArmed(undefined);
    const timer = setTimeout(disarm, Math.max(0, armed.until - Date.now()));
    window.addEventListener("blur", disarm);
    return () => { clearTimeout(timer); window.removeEventListener("blur", disarm); };
  }, [armed]);

  if (ask.type !== "permission_requested") return null;
  if (resolved) return resolved.event.type === "permission_resolved" ? <Answered request={ask} asked={request.at} resolved={resolved.event} /> : null;

  const plan = planOf(ask.tool, ask.input);
  const agentName = t(`agent.${agent ?? "claude"}`);
  const answer = (decision: PermissionDecision, button: HTMLButtonElement, confirmed = false) => {
    if (entry.state.getState().busy) return;
    if (!confirmed && decision.type !== "deny" && risky && (armed?.key !== key || armed.type !== decision.type || Date.now() >= armed.until)) {
      setArmed({ key, type: decision.type, until: Date.now() + 5000 });
      return;
    }
    setArmed(undefined);
    entry.state.setState({ busy: true });
    api
      .sessionPermission(sessionId, ask.request_id, decision)
      .catch(e => {
        if (e instanceof DeadlineError) restoreFocus.current = button;
        flash(describeError(e), e instanceof DeadlineError ? {
          action: { label: t("error.retry"), onClick: () => answer(decision, button, true) },
        } : undefined);
      })
      .finally(() => entry.state.setState({ busy: false }));
  };
  return (
    <div className="permcard" role="group" tabIndex={-1} data-request-id={ask.request_id} onBlur={e => {
      // Moving from the focused card to Allow keeps A → click confirmation; leaving a button disarms it.
      if (e.target instanceof HTMLButtonElement || !e.currentTarget.contains(e.relatedTarget as Node | null)) setArmed(undefined);
    }} aria-label={plan !== null ? t("plan.needs", { agent: agentName }) : t("perm.needs", { agent: agentName, tool: ask.tool })}>
      <RequestCardSections dockToggle={dockToggle} inHistory={inHistory}
        title={<>
          <StateGlyph visual="attention" size={12} />
          <span>{plan !== null ? t("plan.needs", { agent: agentName }) : t(typeof ask.input === "object" && ask.input !== null && typeof (ask.input as { command?: unknown }).command === "string" ? "look08.permission" : "look08.permissionUse", { agent: agentName })}</span>
          {plan === null ? <code className="perm-tool">{ask.tool}</code> : null}
        </>}
        meta={<Countdown deadline={ask.deadline} startedAt={request.at} labelKey="perm.countdown" />}
        actions={<>
          <button type="button" data-permission-action="allow" className={`btn btn-sm perm-allow ${armedType === "allow" ? "btn-outline perm-armed" : "btn-default"}`} disabled={busy} onClick={e => answer({ type: "allow" }, e.currentTarget)}>
            <span className="perm-label">
              <span aria-hidden={armedType === "allow"}>{t(plan !== null ? "plan.approve" : "perm.allow")}{" "}<kbd className="kbd">A</kbd></span>
              <span aria-hidden={armedType !== "allow"}>{t("perm.allowAgain")}{" "}<kbd className="kbd">A</kbd></span>
            </span>
          </button>
          {(ask.choices ?? []).filter(d => d.type === "allow_always" || d.type === "allow_for_session" || d.type === "allow_with_execpolicy").map(d => (
            <button key={d.type} type="button" className={`btn btn-sm ${armedType === d.type ? "btn-outline perm-armed" : "btn-ghost"}`} disabled={busy} onClick={e => answer(d, e.currentTarget)}><span className="perm-label"><span aria-hidden="true" className="perm-sizer">{t("perm.allowAgain")}</span><span>{armedType === d.type ? t("perm.allowAgain") : t(`perm.${d.type}`)}</span><span aria-hidden="true" className="perm-sizer">{t(`perm.${d.type}`)}</span></span></button>
          ))}
          <button type="button" data-permission-action="deny" className="btn btn-outline btn-sm" disabled={busy} onClick={e => answer({ type: "deny", reason: reason.trim() === "" ? null : reason.trim() }, e.currentTarget)}>
            {plan !== null ? t("plan.revise") : t("perm.deny")}
            {" "}<kbd className="kbd">D</kbd>
          </button>
        </>}>
        {risk?.key === key && risk.risky && <p className="perm-risk"><Icon name="alert" size={14} />{t("perm.risky")}</p>}
        {ask.reason ? <p className="perm-reason">{t("look08.reason", { reason: ask.reason })}</p> : null}
        <pre className={plan !== null ? "plan" : undefined}>{expanded === key ? shownInput.full : shownInput.head}</pre>
        {shownInput.count > PERM_INPUT_HEAD && <button type="button" className="btn btn-ghost btn-sm" aria-expanded={expanded === key}
          onClick={() => setExpanded(expanded === key ? undefined : key)}>{expanded === key ? t("rs.perm.showLess") : t("rs.perm.showAll", { n: shownInput.count })}</button>}
        <input ref={reasonRef} className="input input-compact preason" aria-label={plan !== null ? t("plan.reason") : t("perm.reason")} placeholder={plan !== null ? t("plan.reason") : t("perm.reason")} value={reason} onChange={e => entry.state.setState({ reason: e.target.value })} />
      </RequestCardSections>
      <span className="sr-only" aria-live="polite">{armedType ? t("perm.allowAgain") : ""}</span>
    </div>
  );
}
