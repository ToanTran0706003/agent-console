import { useId, useState, type Ref } from "react";
import { ToolRunGroup } from "../features/chat/ToolRunGroup";
import type { ToolsBlock } from "../features/chat/group";
import { useT } from "../i18n";
import { Icon } from "../ui/Icon";

export function TranscriptTools({ block, sessionId, expandRef }: { block: ToolsBlock; sessionId: string; expandRef: Ref<HTMLButtonElement> }) {
  const t = useT();
  const id = useId();
  const [open, setOpen] = useState(true);
  const calls = new Set<string>();
  const running = new Set<string>();
  for (const { event } of block.items) {
    if (event.type === "tool_started") {
      calls.add(event.id);
      running.add(event.id);
    } else if (event.type === "tool_finished") {
      calls.add(event.id);
      running.delete(event.id);
    }
  }
  const parts = [calls.size
    ? t(calls.size === 1 ? "m39b.transcript.toolCall" : "m39b.transcript.toolCalls", { n: calls.size })
    : t("m39b.transcript.fileChanges")];
  if (running.size) parts.push(t("chat.taskGroup.running", { count: running.size }));
  if (block.failed) parts.push(t("chat.taskGroup.failed", { count: block.failed }));
  return (
    <div className="transcript-tools">
      <button ref={expandRef} type="button" className="task-group-head transcript-tool-head" aria-expanded={open} aria-controls={id} onClick={() => setOpen(value => !value)}>
        <Icon name={open ? "chevd" : "chevr"} size={12} />
        <span aria-live="polite">{parts.join(" · ")}</span>
      </button>
      <div id={id} hidden={!open}>
        <ToolRunGroup block={block} expandRef={expandRef} sessionId={sessionId} />
      </div>
    </div>
  );
}
