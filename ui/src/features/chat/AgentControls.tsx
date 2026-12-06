import { useEffect, useRef, useState } from "react";
import type { AgentModel } from "../../bindings/AgentModel";
import type { Session } from "../../bindings/Session";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { ChipLabel } from "../../ui/ChipLabel";
import { Icon, type IconName } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";

function ControlChip({ kind, icon, label, value, title, warning, items, disabled = false }: {
  kind: "model" | "effort" | "context"; icon: IconName; label: string; value: string; title?: string; warning?: boolean; items: MenuItem[]; disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  return <>
    <Tooltip content={`${label}: ${value}${title ? ` · ${title}` : ""}`}>
      <button ref={anchor} type="button" className={`btn btn-ghost btn-xs cchip cchip-${kind}${warning ? " context-warning" : ""}`} disabled={disabled}
        aria-label={`${label}: ${value}`} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(o => !o)}>
        {kind !== "context" ? <Icon name={icon} size={14} /> : null}
        {kind === "context" ? <span className="cchip-label"><span className="cchip-text">{label}: {value}</span></span> : <ChipLabel value={value} options={items.flatMap(i => (i.kind === "item" ? [i.label] : []))} />}<Icon name="chevrons-up-down" size={12} />
      </button>
    </Tooltip>
    {open ? <Menu items={items} anchor={anchor.current ?? undefined} placement="above" label={label} onClose={() => setOpen(false)} /> : null}
  </>;
}

/** S-MD-1: live catalogs, with saved values visible while a process is stopped or starting. */
export function ModelChips({ session }: { session: Session }) {
  const api = useApi();
  const t = useT();
  const [catalog, setCatalog] = useState<{ id: string; models: AgentModel[] }>({ id: session.id, models: [] });
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    let active = true;
    let reported = false;
    const off = api.on("models-changed", e => {
      if (e.session_id === session.id) { reported = true; setCatalog({ id: session.id, models: e.models }); }
    });
    void api.sessionModels(session.id).then(models => {
      if (active && !reported) setCatalog({ id: session.id, models });
    }).catch(e => { if (active) flash(describeError(e)); });
    return () => { active = false; off(); };
  }, [api, session.id]);
  const models = catalog.id === session.id ? catalog.models : [];
  const selected = models.find(m => session.model === null ? m.is_default : m.value === session.model);
  const save = (model: string | null, effort: string | null) => void api.sessionSetModelSettings(session.id, model, effort).catch(e => flash(describeError(e)));
  const defaultLabel = t("controls.default");
  const modelName = (value: string) => value.replace(/\s*\(recommended\)/gi, "").trim();
  const effortName = (value: string) => {
    switch (value) {
      case "none": case "minimal": case "low": case "medium": case "high": case "xhigh": case "max":
        return t(`p4.effort.${value}`);
      default: return value;
    }
  };
  // An unset choice shows what the CLI will use: Claude's "default" alias resolves to a listed model,
  // Codex marks its default model directly. Only before the agent reports do we fall back to the control's name.
  const twin = selected?.resolved_model ? models.find(m => m !== selected && m.resolved_model === selected.resolved_model) : undefined;
  const modelValue = session.model !== null ? modelName(selected?.display_name ?? session.model)
    : twin ? modelName(twin.display_name)
    : selected && selected.value !== "default" ? modelName(selected.display_name)
    : t("controls.modelDefault");
  const effort = session.effort ?? selected?.default_effort ?? null;
  const effortValue = effort === null ? t("controls.effortDefault") : effortName(effort);
  const hasEffort = !selected || selected.supported_efforts.length > 0;
  const summary = hasEffort ? t("composer.settings.summary", { model: modelValue, effort: effortValue }) : `${t("controls.model")}: ${modelValue}`;
  const items: MenuItem[] = [
      { kind: "head", label: t("controls.model") },
      { kind: "item", label: defaultLabel, checked: session.model === null, onSelect: () => save(null, null) },
      ...models.map((m): MenuItem => ({ kind: "item", label: m.display_name, checked: m.value === session.model,
        onSelect: () => save(m.value, session.effort !== null && m.supported_efforts.includes(session.effort) ? session.effort : null) })),
      ...(hasEffort ? [
      { kind: "sep" as const },
      { kind: "head" as const, label: t("controls.effort") },
      { kind: "item" as const, label: defaultLabel, checked: session.effort === null, onSelect: () => save(session.model, null) },
      ...(selected?.supported_efforts ?? []).map((effort): MenuItem => ({ kind: "item", label: effortName(effort), checked: session.effort === effort, onSelect: () => save(session.model, effort) })),
      ] : []),
  ];
  return <>
    <Tooltip content={summary}>
      <button ref={anchor} type="button" className="btn btn-ghost btn-xs cchip cchip-model" aria-label={summary}
        aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(o => !o)}>
        <span className="cchip-model-name">{modelValue}</span>
        {hasEffort ? <span className="cchip-effort-value">{effortValue}</span> : null}
        <Icon name="chevd" size={12} />
      </button>
    </Tooltip>
    {open ? <Menu items={items} anchor={anchor.current ?? undefined} placement="above" label={t("composer.settings.label")} onClose={() => setOpen(false)} /> : null}
  </>;
}

/** S-CX-1, S-CX-2: last saved context plus the session's estimated reported cost. */
export function ContextChip({ session }: { session: Session }) {
  const api = useApi();
  const t = useT();
  const language = useUi(s => s.language);
  const usage = session.context_usage;
  if (!usage) return null;
  const percent = `${Math.round(usage.percent)}%`;
  const cost = session.cost_usd === null ? t("p4.cost.pending") : new Intl.NumberFormat(locales[language], { style: "currency", currency: "USD" }).format(session.cost_usd);
  const title = t("controls.context.hint", { used: usage.used_tokens, max: usage.max_tokens, cost });
  return <ControlChip kind="context" icon="activity" label={t("controls.context")} value={percent} title={title} warning={usage.percent >= 80} disabled={session.state !== "waiting_input"} items={[
    { kind: "head", label: t("controls.context") },
    { kind: "item", label: t("controls.compact"), onSelect: () => void api.sessionCompact(session.id).catch(e => flash(describeError(e))) },
  ]} />;
}
