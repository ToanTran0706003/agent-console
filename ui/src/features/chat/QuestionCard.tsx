import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { AskQuestion } from "../../bindings/AskQuestion";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { DeadlineError } from "../../ipc/deadline";
import { useSessions } from "../../state/sessions";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { formatCountdown } from "./PermissionCard";
import "./permission.css";
import "./question.css";

/** What the user has done to one question so far. */
type Draft = { picked: string[]; other: string; otherOn: boolean };
const EMPTY: Draft = { picked: [], other: "", otherOn: false };

/** A question without options can only be answered by typing. */
const typedOnly = (q: AskQuestion) => q.options.length === 0;

/** What goes back for one question: the labels picked, then the text typed (when it is in use). */
function answerOf(q: AskQuestion, d: Draft): string[] {
  const typed = d.otherOn || typedOnly(q) ? d.other.trim() : "";
  return [...d.picked, ...(typed === "" ? [] : [typed])];
}

/** One question: its chip, the text, and the options as toggles (one at a time, unless the agent allows several), then "Other…". */
function Ask(props: { question: AskQuestion; draft: Draft; busy: boolean; onChange: (d: Draft) => void }) {
  const t = useT();
  const { question: q, draft, busy, onChange } = props;
  const pick = (label: string) => {
    const on = draft.picked.includes(label);
    const picked = q.multi_select ? (on ? draft.picked.filter(l => l !== label) : [...draft.picked, label]) : on ? [] : [label];
    onChange({ ...draft, picked, otherOn: q.multi_select ? draft.otherOn : false });
  };
  const toggleOther = () => onChange({ ...draft, otherOn: !draft.otherOn, picked: q.multi_select ? draft.picked : [] });
  const typing = draft.otherOn || typedOnly(q);
  return (
    <fieldset className="ask-q" disabled={busy}>
      <legend>
        {q.header ? <span className="ask-chip">{q.header}</span> : null}
        <span className="ask-text">{q.question}</span>
      </legend>
      {q.multi_select ? <span className="ask-hint">{t("ask.multi")}</span> : null}
      {q.options.length > 0 ? (
        <div className="ask-opts">
          {q.options.map(o => (
            <button key={o.label} type="button" className="ask-opt" aria-pressed={draft.picked.includes(o.label)} onClick={() => pick(o.label)}>
              <b><Icon name="check" size={14} />{o.label}</b>
              {o.description ? <span>{o.description}</span> : null}
            </button>
          ))}
          {q.allow_other ? (
            <button type="button" className="ask-opt" aria-pressed={draft.otherOn} onClick={toggleOther}>
              <b><Icon name="check" size={14} />{t("ask.other")}</b>
            </button>
          ) : null}
        </div>
      ) : null}
      {typing ? (
        <input
          className="input input-compact ask-other"
          type={q.secret ? "password" : "text"}
          autoComplete="off"
          aria-label={t("ask.otherLabel")}
          placeholder={t("ask.otherLabel")}
          value={draft.other}
          onChange={e => onChange({ ...draft, other: e.target.value })}
        />
      ) : null}
    </fieldset>
  );
}

/** A question that was answered, in one line: what you did, and the answers (a secret shows as dots: the core never kept it). */
function Answered(props: { resolved: Extract<TranscriptItem["event"], { type: "question_resolved" }> }) {
  const t = useT();
  const { answers, auto, app_closed } = props.resolved;
  const label = app_closed ? t("request.app_closed") : answers ? t("ask.answered") : auto ? t("ask.autoDeclined") : t("ask.declined");
  const shown = answers ? answers.map(a => a.join(", ")).join(" · ") : "";
  const look = app_closed ? "closed" : answers ? "ok" : "no";
  return (
    <div className={`tr-sys ${look}`}>
      <span>
        <Icon name={look === "closed" ? "stop" : look === "ok" ? "check" : "x"} size={12} />
        {shown ? `${label} · ${shown}` : label}
      </span>
    </div>
  );
}

/**
 * A question of the agent (S-CH-11): Claude's `AskUserQuestion`, Codex's `request_user_input`. While nobody has answered it
 * is a card: each question with its options as buttons (several when the agent allows it), a box for an answer of the
 * user's own, Answer (once every question has one) and Skip, and the time left before the core skips it on its own (it
 * only shows the clock: the core decides). A and D, the permission keys, do nothing here. Once answered it is one line.
 */
export function QuestionCard(props: { sessionId: string; request: TranscriptItem; resolved?: TranscriptItem }) {
  const { sessionId, request, resolved } = props;
  const t = useT();
  const api = useApi();
  const agent = useSessions(s => s.byId[sessionId]?.agent);
  const ask = request.event;
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [busy, setBusy] = useState(false);
  const sending = useRef(false);
  const restoreFocus = useRef<HTMLButtonElement | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const waiting = resolved === undefined;

  useLayoutEffect(() => {
    if (busy) return;
    const button = restoreFocus.current;
    restoreFocus.current = null;
    if (button?.isConnected && button.ownerDocument.activeElement === button.ownerDocument.body) button.focus({ preventScroll: true });
  }, [busy]);

  useEffect(() => {
    if (!waiting) return;
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, [waiting]);

  if (ask.type !== "question_asked") return null;
  if (resolved) return resolved.event.type === "question_resolved" ? <Answered resolved={resolved.event} /> : null;

  const draftAt = (i: number) => drafts[i] ?? EMPTY;
  const answers = ask.questions.map((q, i) => answerOf(q, draftAt(i)));
  const complete = answers.every(a => a.length > 0);
  const send = (given: string[][] | null, button: HTMLButtonElement) => {
    if (sending.current) return;
    sending.current = true;
    setBusy(true);
    api
      .sessionAnswerQuestion(sessionId, ask.request_id, given)
      .catch(e => {
        if (e instanceof DeadlineError) restoreFocus.current = button;
        flash(describeError(e), e instanceof DeadlineError ? {
          action: { label: t("error.retry"), onClick: () => send(given, button) },
        } : undefined);
      })
      .finally(() => { sending.current = false; setBusy(false); });
  };
  const name = t("ask.needs", { agent: t(`agent.${agent ?? "claude"}`) });
  return (
    <div className="permcard askcard" role="group" tabIndex={-1} data-request-id={ask.request_id} aria-label={name}>
      <div className="ph">
        <Icon name="info" size={16} />
        <b>{name}</b>
      </div>
      {ask.questions.map((q, i) => (
        <Ask key={i} question={q} draft={draftAt(i)} busy={busy} onChange={d => setDrafts(ds => ask.questions.map((_, j) => (j === i ? d : (ds[j] ?? EMPTY))))} />
      ))}
      <div className="acts">
        <button type="button" className="btn btn-default btn-sm" disabled={busy || !complete} onClick={e => send(answers, e.currentTarget)}>
          {t("ask.submit")}
        </button>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={e => send(null, e.currentTarget)}>
          {t("ask.skip")}
        </button>
        <span className="pcd" role="timer">
          {t("ask.countdown", { mmss: formatCountdown(Date.parse(ask.deadline) - now) })}
        </span>
      </div>
    </div>
  );
}
