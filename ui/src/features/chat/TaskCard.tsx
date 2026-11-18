import { useState } from "react";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import type { TaskBlock } from "./group";

const STATUS_ICON = { completed: "check", failed: "alert", stopped: "stop" } as const;

export function TaskCard({ block }: { block: TaskBlock }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const { agentType, background, description, progress, status, summary } = block;
  const source = block.item.event;
  const backgroundCommand = background && agentType === null
    && !(source.type === "tool_started" && (source.name === "Agent" || source.name === "Task"));
  const label = t(backgroundCommand ? "chat.task.command" : "chat.task.agent");
  const backgroundLabel = t(backgroundCommand ? "chat.task.command" : "chat.task.background");
  const running = status === "running";

  return (
    <div className="tr-tools task-card" role="group" aria-label={description
      ? t(backgroundCommand ? "chat.task.commandLabel" : "chat.task.agentLabel", { description })
      : label}>
      <div className="task-head">
        <Icon name={backgroundCommand ? "terminal" : "bot"} size={14} />
        <div className="task-heading">
          <Tooltip content={description || label}>
            <strong className="task-title">{description || label}</strong>
          </Tooltip>
          {agentType ? <Tooltip content={agentType}>
            <span className="badge badge-secondary task-chip" translate="no"><span>{agentType}</span></span>
          </Tooltip> : null}
          {background && (description || !backgroundCommand) ? (
            <span className="badge badge-secondary task-chip"><span>{backgroundLabel}</span></span>
          ) : null}
        </div>
        <span className={`task-status ${status}`}>
          {running ? <span className="task-spinner" aria-hidden="true" /> : <Icon name={STATUS_ICON[status]} size={14} />}
          {t(`chat.task.${status}`)}
        </span>
      </div>
      {running || (status === "stopped" && progress) ? <div className="task-progress" aria-live={running ? "polite" : undefined}>{progress}</div> : null}
      {!running && summary ? (
        <>
          <button type="button" className="btn btn-ghost btn-xs task-toggle" aria-expanded={open} onClick={() => setOpen(value => !value)}>
            <Icon name={open ? "chevd" : "chevr"} size={12} />
            {t(open ? "chat.task.hide" : "chat.task.show")}
          </button>
          {open ? <p className="task-summary">{summary}</p> : null}
        </>
      ) : null}
    </div>
  );
}
