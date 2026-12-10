import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useTranscript } from "../../state/transcript";
import { agentError, endsMissing, missingIsCurrent } from "./group";
import { callLabel } from "./ToolRunGroup";
import { flash } from "../../ui/flash";
import { Icon, type IconName } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import "./composer.css";
import "./chat.css";

/**
 * The newest problem of a transcript (S-CH-8, S-CH-19): an error, an exit with a code other than 0, or a missing
 * conversation, whose run's exit is part of it.
 */
function lastProblem(items: TranscriptItem[] | undefined): TranscriptItem | undefined {
  for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
    const event = items![i]!.event;
    if (event.type === "error" || event.type === "conversation_missing") return items![i];
    if (event.type === "exited" && event.code !== 0 && !endsMissing(items!, i)) return items![i];
  }
  return undefined;
}

/** The title of that problem. */
function problemTitle(problem: TranscriptItem | undefined, t: ReturnType<typeof useT>): string {
  const event = problem?.event;
  if (event?.type === "error") return agentError(event.message, t).title;
  if (event?.type === "exited") {
    return event.code === null ? t("terminal.exited") : t("terminal.exitedCode", { code: String(event.code) });
  }
  return agentError("", t).title;
}

function Hint(props: { tone: "work" | "attention" | "fail"; children: ReactNode }) {
  return (
    <div className="cstate">
      {props.children}
    </div>
  );
}

/**
 * Key hints while typing, or the current permission/error above the message card (S-CH-8).
 */
export function HintLine(props: { sessionId: string; kind?: "keys" | "state" }) {
  const t = useT();
  const state = useSessions(s => s.byId[props.sessionId]?.state);
  const items = useTranscript(s => s.bySession[props.sessionId]);
  const enterQueues = useSettings(s => s.settings?.chat.enter_queues) ?? SETTINGS_BLOCK_DEFAULTS.chat.enter_queues;
  if (props.kind === "keys" || (!props.kind && state === "working")) return <Hint tone="work">{t(enterQueues ? "hint.working" : "hint.working.steer")}</Hint>;
  if (state === "needs_permission") return <Hint tone="attention">{t("hint.permission")}</Hint>;
  if (state === "error") {
    const problem = lastProblem(items);
    // S-CH-19: Restart would resume the same missing conversation
    if (problem?.event.type === "conversation_missing" && missingIsCurrent(items, problem.seq)) {
      return <Hint tone="fail">{t("m31t03b.missingTitle")}<NewConversationButton sessionId={props.sessionId} className="cstate-restart" /></Hint>;
    }
    return <Hint tone="fail">{t("hint.error", { message: problemTitle(problem, t) })}<RestartButton sessionId={props.sessionId} /></Hint>;
  }
  return null;
}

/** A session action in an error notice: busy while it runs; the session it answers goes in the store, a failure flashes. */
function SessionAction(props: { run: () => Promise<Session>; icon: IconName; label: string; className: string }) {
  const [busy, setBusy] = useState(false);
  return <button type="button" className={`btn btn-outline btn-xs ${props.className}`} disabled={busy} aria-busy={busy} onClick={() => {
    setBusy(true);
    void props.run().then(session => useSessions.getState().upsert(session), e => flash(describeError(e)))
      .finally(() => setBusy(false));
  }}><Icon name={props.icon} size={12} />{props.label}</button>;
}

/** M22-T01n: the Restart the session header had, in the error notice where the error shows (it wakes the agent again). */
function RestartButton({ sessionId }: { sessionId: string }) {
  const t = useT();
  const api = useApi();
  return <SessionAction run={() => api.sessionWake(sessionId)} icon="refresh" label={t("a2a.restart")} className="cstate-restart" />;
}

/** S-CH-19: "Start a new conversation": the missing conversation is forgotten and the agent starts fresh. */
export function NewConversationButton({ sessionId, className }: { sessionId: string; className: string }) {
  const t = useT();
  const api = useApi();
  return <SessionAction run={() => api.sessionNewConversation(sessionId)} icon="plus" label={t("m31t03b.startNew")} className={className} />;
}

/** Only completed transcript items change the tool selection; clock ticks stay inside ToolClock. */
export function LiveActivity({ sessionId }: { sessionId: string }) {
  const t = useT();
  const items = useTranscript(s => s.bySession[sessionId]);
  const tool = useMemo(() => {
    const finished = new Set<string>();
    for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
      const item = items![i]!;
      const event = item.event;
      if (["turn_completed", "session_started", "error", "exited"].includes(event.type)) break;
      if (event.type === "tool_finished") finished.add(event.id);
      else if (event.type === "tool_started" && !finished.has(event.id)) return item;
    }
    return undefined;
  }, [items]);
  return <span className="prompt-activity"><StateGlyph visual="work" />{tool
    ? <ToolClock key={`${sessionId}:${tool.seq}`} item={tool} /> : t("state.working")}</span>;
}

/** Elapsed seconds as m:ss, or h:mm:ss from an hour (a step of three weeks read "31172:09"). */
export function clockText(seconds: number): string {
  const s = String(seconds % 60).padStart(2, "0");
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? `${minutes}:${s}` : `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}:${s}`;
}

/** The running step in words ("Chạy npm test", "Chờ worker bất kỳ"), never a raw `mcp__…` name, and its clock. */
function ToolClock({ item }: { item: TranscriptItem }) {
  const t = useT();
  const [now, setNow] = useState(() => Date.now());
  const mountedAt = useRef(now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const start = Date.parse(item.at);
  const seconds = Math.max(0, Math.floor((now - (Number.isFinite(start) ? start : mountedAt.current)) / 1000));
  const label = item.event.type === "tool_started" ? callLabel(item.event.name, item.event.input, t) : null;
  const name = label ? [label.verb, label.target].filter(Boolean).join(" ") : "";
  return <><span className="prompt-step" title={name}>{name}</span> · <span className="prompt-elapsed">{clockText(seconds)}</span></>;
}
