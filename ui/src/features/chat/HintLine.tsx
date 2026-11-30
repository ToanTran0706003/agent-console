import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useTranscript } from "../../state/transcript";
import { agentError } from "./group";
import { StateGlyph } from "../../ui/StateGlyph";
import "./composer.css";

/** The text of the newest error of a transcript, or `null`. */
function lastError(items: TranscriptItem[] | undefined): string | null {
  for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
    const event = items![i]!.event;
    if (event.type === "error") return event.message;
  }
  return null;
}

function Hint(props: { tone: "work" | "attention" | "fail"; children: ReactNode }) {
  return (
    <div className="cstate">
      {props.children}
    </div>
  );
}

/**
 * Key hints while typing, or the current permission/error beside the prompt location (S-CH-8).
 */
export function HintLine(props: { sessionId: string; kind?: "keys" | "state" }) {
  const t = useT();
  const state = useSessions(s => s.byId[props.sessionId]?.state);
  const items = useTranscript(s => s.bySession[props.sessionId]);
  const enterQueues = useSettings(s => s.settings?.chat.enter_queues) ?? SETTINGS_BLOCK_DEFAULTS.chat.enter_queues;
  if (props.kind === "keys" || (!props.kind && state === "working")) return <Hint tone="work">{t(enterQueues ? "hint.working" : "hint.working.steer")}</Hint>;
  if (state === "needs_permission") return <Hint tone="attention">{t("hint.permission")}</Hint>;
  if (state === "error") {
    const { title } = agentError(lastError(items) ?? "", t);
    return <Hint tone="fail">{t("hint.error", { message: title })}</Hint>;
  }
  return null;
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

function ToolClock({ item }: { item: TranscriptItem }) {
  const [now, setNow] = useState(() => Date.now());
  const mountedAt = useRef(now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const start = Date.parse(item.at);
  const seconds = Math.max(0, Math.floor((now - (Number.isFinite(start) ? start : mountedAt.current)) / 1000));
  const clock = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  return <>{item.event.type === "tool_started" ? item.event.name : ""} · <span className="prompt-elapsed">{clock}</span></>;
}
