import type { ReactNode } from "react";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useTranscript } from "../../state/transcript";
import { noticeText } from "./group";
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
 * One line above the box that says what Enter does now (S-CH-8): while the agent works, what the keys do; while it waits
 * for a permission, where to answer; after an error, what happened and how to go on. Nothing otherwise.
 */
export function HintLine(props: { sessionId: string }) {
  const t = useT();
  const state = useSessions(s => s.byId[props.sessionId]?.state);
  const items = useTranscript(s => s.bySession[props.sessionId]);
  const enterQueues = useSettings(s => s.settings?.chat.enter_queues) ?? SETTINGS_BLOCK_DEFAULTS.chat.enter_queues;
  if (state === "working") return <Hint tone="work">{t(enterQueues ? "hint.working" : "hint.working.steer")}</Hint>;
  if (state === "needs_permission") return <Hint tone="attention">{t("hint.permission")}</Hint>;
  if (state === "error") {
    const message = lastError(items);
    return <Hint tone="fail">{t("hint.error", { message: message === null ? t("state.error") : noticeText(message, t) })}</Hint>;
  }
  return null;
}
