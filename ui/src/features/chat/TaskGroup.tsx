import { useEffect, useState } from "react";
import { locales, useT, type UiLanguage } from "../../i18n";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { Tooltip } from "../../ui/Tooltip";
import type { TaskBlock, TaskGroupBlock } from "./group";
import { TaskCard } from "./TaskCard";
import { formatDuration } from "./TurnReceipt";

export function modelShortName(id: string): string {
  const match = /^claude-(haiku|sonnet|opus|fable)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?$/.exec(id);
  return match ? `${match[1]![0]!.toUpperCase()}${match[1]!.slice(1)} ${match[2]}${match[3] ? `.${match[3]}` : ""}` : id;
}

export function formatTokens(n: number, language: UiLanguage): string {
  if (n < 1000) return String(n);
  // Switch units when rounding to one decimal would display 1,000k.
  const millions = Math.round(n / 100) >= 10_000;
  return new Intl.NumberFormat(locales[language], { maximumFractionDigits: 1 }).format(n / (millions ? 1_000_000 : 1000)) + (millions ? "M" : "k");
}

function TaskRow({ task }: { task: TaskBlock }) {
  const t = useT();
  const language = useUi(state => state.language);
  const [open, setOpen] = useState(false);
  const tokens = task.usage?.total_tokens;
  return <div className="task-group-item">
    <button type="button" className="task-group-row" aria-expanded={open} onClick={() => setOpen(value => !value)}>
      <StateGlyph visual={task.status === "running" ? "work" : task.status === "completed" ? "done" : task.status === "failed" ? "fail" : "idle"} />
      <Tooltip content={task.description}><span className="task-group-description">{task.description}</span></Tooltip>
      {task.model ? <span className="badge badge-secondary task-group-model" translate="no">{modelShortName(task.model)}</span> : null}
      {task.status === "running" && task.tool ? <span className="task-group-tool" translate="no">{task.tool}</span> : null}
      <span className={`task-group-status ${task.status}`}>{t(`chat.task.${task.status}`)}{tokens != null ? ` · ${t("chat.taskGroup.tokens", { tokens: formatTokens(tokens, language) })}` : ""}</span>
    </button>
    {open ? <TaskCard block={task} expanded /> : null}
  </div>;
}

export function TaskGroup({ block }: { block: TaskGroupBlock }) {
  const t = useT();
  const language = useUi(state => state.language);
  const [open, setOpen] = useState(true);
  const [now, setNow] = useState(Date.now);
  const { tasks } = block;
  const running = tasks.filter(task => task.status === "running").length;
  useEffect(() => {
    if (!running) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running > 0]);
  const parts = [t("chat.taskGroup.header", { count: tasks.length })];
  if (running) parts.push(t("chat.taskGroup.running", { count: running }));
  else for (const [status, key] of [["completed", "done"], ["failed", "failed"], ["stopped", "stopped"]] as const) {
    const count = tasks.filter(task => task.status === status).length;
    if (count) parts.push(t(`chat.taskGroup.${key}`, { count }));
  }
  const starts = tasks.map(task => Date.parse(task.startedAt));
  const ends = tasks.map(task => task.endedAt === null ? NaN : Date.parse(task.endedAt));
  if (tasks.length && starts.every(Number.isFinite) && (running || ends.every(Number.isFinite))) {
    parts.push(formatDuration(Math.max(0, (running ? now : Math.max(...ends)) - Math.min(...starts)), t));
  }
  const tokens = tasks.flatMap(task => task.usage?.total_tokens == null ? [] : [task.usage.total_tokens]);
  if (tokens.length) parts.push(t("chat.taskGroup.tokens", { tokens: formatTokens(tokens.reduce((sum, n) => sum + n, 0), language) }));
  return <section className="task-group">
    <button type="button" className="task-group-head" aria-expanded={open} onClick={() => setOpen(value => !value)}>
      <Icon name={open ? "chevd" : "chevr"} size={12} />
      <span>{parts.join(" · ")}</span>
    </button>
    {open ? <div className="task-group-rows">{tasks.map(task => <TaskRow key={task.item.seq} task={task} />)}</div> : null}
  </section>;
}
