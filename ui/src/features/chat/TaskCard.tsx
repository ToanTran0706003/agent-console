import { useState } from "react";
import { useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { isBackgroundCommand, type TaskBlock } from "./group";
import { formatTokens } from "./TaskGroup";
import { formatDuration } from "./TurnReceipt";

const STATUS_ICON = { completed: "check", failed: "alert", stopped: "stop" } as const;

export function TaskCard({ block, expanded = false }: { block: TaskBlock; expanded?: boolean }) {
  const t = useT();
  const language = useUi(state => state.language);
  const [open, setOpen] = useState(false);
  const [stepsOpen, setStepsOpen] = useState(false);
  const { agentType, background, description, progress, status, summary, steps } = block;
  const backgroundCommand = isBackgroundCommand(block);
  const label = t(backgroundCommand ? "chat.task.command" : "chat.task.agent");
  const backgroundLabel = t(backgroundCommand ? "chat.task.command" : "chat.task.background");
  const running = status === "running";
  const visibleSteps = expanded || stepsOpen ? steps : running ? steps.slice(-3) : [];
  const newestStep = steps[steps.length - 1];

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
          {block.usage?.duration_ms != null ? <span className="task-metadata">· {formatDuration(block.usage.duration_ms, t)}</span> : null}
          {block.usage?.total_tokens != null ? <span className="task-metadata">· {t("chat.taskGroup.tokens", { tokens: formatTokens(block.usage.total_tokens, language) })}</span> : null}
        </div>
        <span className={`task-status ${status}`}>
          {running ? <span className="task-spinner" aria-hidden="true" /> : <Icon name={STATUS_ICON[status]} size={14} />}
          {t(`chat.task.${status}`)}
        </span>
      </div>
      {running || (status === "stopped" && progress) ? <div className="task-progress" aria-live={running && !steps.length ? "polite" : undefined}>{progress}</div> : null}
      {running ? <div className="sr-only" aria-live="polite" aria-atomic="true">
        {newestStep ? [newestStep.tool, newestStep.text, newestStep.ok === false ? t("task.stepFailed") : null].filter(Boolean).join(" ") : ""}
      </div> : null}
      {steps.length ? (
        <>
          <div className="task-steps">
            {visibleSteps.map(step => (
              <div key={step.id} className={`task-step${step.ok === false ? " failed" : ""}`}>
                <Icon size={14} name={step.tool === null ? "chat"
                  : step.tool === "Bash" || step.tool === "PowerShell" ? "terminal"
                  : ["Read", "Write", "Edit"].includes(step.tool) ? "file" : "zap"} />
                {step.tool !== null ? <span className="task-step-tool" translate="no">{step.tool}</span> : null}
                <span className="task-step-text" title={step.text}>{step.text}</span>
                {step.ok === false ? <span className="task-step-result">
                  <Icon name="alert" size={14} />
                  <span className="sr-only">{t("task.stepFailed")}</span>
                </span> : step.ok === true ? <Icon name="check" size={14} /> : null}
              </div>
            ))}
          </div>
          {visibleSteps.length ? <p className="task-read-only">{t("task.readOnly")}</p> : null}
          {!expanded && (!running || steps.length > 3) ? <button type="button" className="btn btn-ghost btn-xs task-toggle" aria-expanded={stepsOpen} onClick={() => setStepsOpen(value => !value)}>
            <Icon name={stepsOpen ? "chevd" : "chevr"} size={12} />
            {t("task.steps", { n: steps.length })}
          </button> : null}
        </>
      ) : null}
      {!running && summary ? (
        <>
          {!expanded ? <button type="button" className="btn btn-ghost btn-xs task-toggle" aria-expanded={open} onClick={() => setOpen(value => !value)}>
            <Icon name={open ? "chevd" : "chevr"} size={12} />
            {t(open ? "chat.task.hide" : "chat.task.show")}
          </button> : null}
          {expanded || open ? <p className="task-summary">{summary}</p> : null}
        </>
      ) : null}
    </div>
  );
}
