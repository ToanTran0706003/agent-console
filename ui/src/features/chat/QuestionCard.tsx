import { useLayoutEffect, useRef } from "react";
import type { AskQuestion } from "../../bindings/AskQuestion";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { DeadlineError } from "../../ipc/deadline";
import { useSessions } from "../../state/sessions";
import { RequestCardSections, type RequestCardPlacement } from "../../next/RequestCardSections";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { Countdown } from "./PermissionCard";
import { useRequestCaret, useRequestDraft, type QuestionDraft, type RequestDraftEntry } from "./requestDraft";
import "./permission.css";
import "./question.css";

const EMPTY: QuestionDraft = { picked: [], other: "", otherOn: false };

/** A question without options can only be answered by typing. */
const typedOnly = (q: AskQuestion) => q.options.length === 0;

/** What goes back for one question: the labels picked, then the text typed (when it is in use). */
function answerOf(q: AskQuestion, d: QuestionDraft): string[] {
  const typed = d.otherOn || typedOnly(q) ? d.other.trim() : "";
  return [...d.picked, ...(typed === "" ? [] : [typed])];
}

/** One question: its chip, the text, and the options as toggles (one at a time, unless the agent allows several), then "Other…". */
function Ask(props: { question: AskQuestion; draft: QuestionDraft; busy: boolean; onChange: (d: QuestionDraft) => void; entry: RequestDraftEntry; index: number }) {
  const t = useT();
  const { question: q, draft, busy, onChange } = props;
  const inputRef = useRequestCaret(props.entry, props.index);
  const pick = (label: string) => {
    const on = draft.picked.includes(label);
    const picked = q.multi_select ? (on ? draft.picked.filter(l => l !== label) : [...draft.picked, label]) : on ? [] : [label];
    onChange({ ...draft, picked, otherOn: q.multi_select ? draft.otherOn : false });
  };
  const toggleOther = () => onChange({ ...draft, otherOn: !draft.otherOn, picked: q.multi_select ? draft.picked : [] });
  const typing = draft.otherOn || typedOnly(q);
  return (
    <fieldset className="ask-q" disabled={busy} aria-label={props.index === 0 ? q.question : undefined}>
      {props.index !== 0 && <legend>
        {q.header ? <span className="ask-chip">{q.header}</span> : null}
        <span className="ask-text">{q.question}</span>
      </legend>}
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
          ref={inputRef}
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
        <StateGlyph visual={look === "closed" ? "idle" : look === "ok" ? "done" : "fail"} />
        <span className="request-answer-label" title={shown ? `${label} · ${shown}` : label}>{shown ? `${label} · ${shown}` : label}</span>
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
export function QuestionCard(props: RequestCardPlacement & { sessionId: string; request: TranscriptItem; resolved?: TranscriptItem }) {
  const { sessionId, request, resolved, dockToggle, inHistory } = props;
  const t = useT();
  const api = useApi();
  const agent = useSessions(s => s.byId[sessionId]?.agent);
  const ask = request.event;
  const { entry, draft: { answers: drafts, busy } } = useRequestDraft(sessionId, request, resolved === undefined);
  const restoreFocus = useRef<HTMLButtonElement | null>(null);

  useLayoutEffect(() => {
    if (busy) return;
    const button = restoreFocus.current;
    restoreFocus.current = null;
    if (button?.isConnected && button.ownerDocument.activeElement === button.ownerDocument.body) button.focus({ preventScroll: true });
  }, [busy]);

  if (ask.type !== "question_asked") return null;
  if (resolved) return resolved.event.type === "question_resolved" ? <Answered resolved={resolved.event} /> : null;

  const draftAt = (i: number) => drafts[i] ?? EMPTY;
  const answers = ask.questions.map((q, i) => answerOf(q, draftAt(i)));
  const complete = answers.every(a => a.length > 0);
  const send = (given: string[][] | null, button: HTMLButtonElement) => {
    if (entry.state.getState().busy) return;
    entry.state.setState({ busy: true });
    api
      .sessionAnswerQuestion(sessionId, ask.request_id, given)
      .catch(e => {
        if (e instanceof DeadlineError) restoreFocus.current = button;
        flash(describeError(e), e instanceof DeadlineError ? {
          action: { label: t("error.retry"), onClick: () => send(given, button) },
        } : undefined);
      })
      .finally(() => entry.state.setState({ busy: false }));
  };
  const name = t("ask.needs", { agent: t(`agent.${agent ?? "claude"}`) });
  const first = ask.questions[0];
  return (
    <div className="permcard askcard" role="group" tabIndex={-1} data-request-id={ask.request_id} aria-label={name}>
      <RequestCardSections dockToggle={dockToggle} inHistory={inHistory}
        title={<>{first?.header && <span className="ask-chip">{first.header}</span>}{first?.question || name}</>}
        meta={<Countdown deadline={ask.deadline} startedAt={request.at} labelKey="ask.countdown" />}
        actions={<>
          <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={e => send(null, e.currentTarget)}>
            {t("ask.skip")}
          </button>
          <button type="button" className="btn btn-default btn-sm" disabled={busy || !complete} onClick={e => send(answers, e.currentTarget)}>
            {t("ask.submit")}
          </button>
        </>}>
        {ask.questions.map((q, i) => (
          <Ask key={i} question={q} draft={draftAt(i)} busy={busy} entry={entry} index={i}
            onChange={d => entry.state.setState(state => ({ answers: ask.questions.map((_, j) => j === i ? d : (state.answers[j] ?? EMPTY)) }))} />
        ))}
      </RequestCardSections>
    </div>
  );
}
