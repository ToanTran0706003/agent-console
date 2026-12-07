import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { AgentModel } from "../../bindings/AgentModel";
import type { Session } from "../../bindings/Session";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { ChipLabel } from "../../ui/ChipLabel";
import { Icon, type IconName } from "../../ui/Icon";
import { composing } from "../../ui/hotkeys";
import { Menu, type MenuItem } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { fold } from "../palette/search";
import { modelShortName } from "./TaskGroup";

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

type ModelRow = { value: string | null; name: string; resolvedName?: string; checked: boolean };

function modelName(value: string) {
  return value.replace(/\s*\(recommended\)/gi, "").trim();
}

function ModelPicker({ rows, efforts, effort, nameEffort, onModel, onEffort }: {
  rows: ModelRow[];
  efforts: string[];
  effort: string | null;
  nameEffort: (value: string) => string;
  onModel: (value: string | null) => void;
  onEffort: (value: string | null) => void;
}) {
  const t = useT();
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const search = fold(query.trim());
  const choices = rows.filter(row => fold(row.name).includes(search) || fold(row.resolvedName ?? "").includes(search));
  const index = Math.min(activeIndex ?? Math.max(0, choices.findIndex(row => row.checked)), choices.length - 1);
  const active = choices[index];
  const activeId = active ? `${id}-${index}` : undefined;

  useLayoutEffect(() => {
    const box = list.current;
    const row = activeId ? document.getElementById(activeId) : null;
    if (!box || !row) return;
    const bounds = box.getBoundingClientRect();
    const option = row.getBoundingClientRect();
    if (option.bottom > bounds.bottom) box.scrollTop += option.bottom - bounds.bottom;
    else if (option.top < bounds.top) box.scrollTop += option.top - bounds.top;
  }, [activeId, active?.value]);

  return <>
    <input
      className="input input-compact composer-model-search" type="text" role="combobox" autoComplete="off"
      aria-label={t("composer.settings.search")} placeholder={t("composer.settings.search")}
      aria-autocomplete="list" aria-expanded="true" aria-controls={id} aria-activedescendant={activeId} value={query}
      onChange={event => { setQuery(event.currentTarget.value); setActiveIndex(0); }}
      onKeyDown={event => {
        if (composing(event)) return;
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault();
          if (choices.length) setActiveIndex((index + (event.key === "ArrowDown" ? 1 : -1) + choices.length) % choices.length);
        } else if (event.key === "Enter") {
          event.preventDefault();
          if (active) onModel(active.value);
        }
      }}
    />
    <div ref={list} id={id} role="listbox" tabIndex={-1} aria-label={t("controls.model")} className="composer-model-list">
      {choices.map((row, at) => (
        <button
          type="button" key={row.value ?? ""} id={`${id}-${at}`} role="option" tabIndex={-1}
          aria-selected={row.checked} aria-label={row.resolvedName ? `${row.name} · ${row.resolvedName}` : undefined}
          data-active={at === index} className="menu-item composer-model-option"
          onMouseDown={event => event.preventDefault()} onClick={() => onModel(row.value)}
        >
          <span className="menu-label">{row.name}{row.resolvedName ? <span className="composer-model-resolved"> · {row.resolvedName}</span> : null}</span>
          <span className="ck">{row.checked ? <Icon name="check" size={15} /> : null}</span>
        </button>
      ))}
    </div>
    {!choices.length ? <div role="status" className="composer-model-empty">{t("composer.settings.noModel")}</div> : null}
    {efforts.length ? <EffortSlider {...{ efforts, effort, nameEffort, onEffort }} /> : null}
  </>;
}

function EffortSlider({ efforts, effort, nameEffort, onEffort }: {
  efforts: string[];
  effort: string | null;
  nameEffort: (value: string) => string;
  onEffort: (value: string | null) => void;
}) {
  const t = useT();
  const stops = [null, ...efforts];
  const index = Math.max(0, stops.indexOf(effort));
  const label = index === 0 ? t("controls.effortDefault") : nameEffort(efforts[index - 1]!);
  function select(at: number) {
    if (at >= 0 && at < stops.length && at !== index) onEffort(stops[at] ?? null);
  }
  return (
    <div className="composer-effort">
      <div className="composer-effort-slider">
        <div className="composer-effort-dots" aria-hidden="true">
          {stops.map(stop => <span key={stop ?? ""} />)}
        </div>
        <input
          type="range" min={0} max={stops.length - 1} step={1} value={index}
          aria-label={t("controls.effort")} aria-valuetext={label}
          onChange={event => select(event.currentTarget.valueAsNumber)}
          onKeyDown={event => {
            if (composing(event)) return;
            const { key } = event;
            const next = key === "ArrowLeft" ? index - 1 : key === "ArrowRight" ? index + 1
              : key === "Home" ? 0 : key === "End" ? stops.length - 1 : null;
            if (next === null) return;
            event.preventDefault();
            select(next);
          }}
        />
      </div>
      <span className="composer-effort-value">{label}</span>
    </div>
  );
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
  const catalogDefault = models.find(m => m.is_default);
  const selected = session.model === null ? catalogDefault : models.find(m => m.value === session.model);
  const defaultSelected = session.model === null || (catalogDefault !== undefined && selected === catalogDefault)
    || (session.agent === "claude" && session.model === "default" && !selected);
  const save = (model: string | null, effort: string | null) => void api.sessionSetModelSettings(session.id, model, effort).catch(e => flash(describeError(e)));
  const effortName = (value: string) => {
    switch (value) {
      case "none": case "minimal": case "low": case "medium": case "high": case "xhigh": case "max":
        return t(`p4.effort.${value}`);
      default: return value;
    }
  };
  // Claude's default is an alias. Codex marks its concrete default model in the catalog.
  const twin = catalogDefault?.resolved_model
    ? models.find(m => m !== catalogDefault && m.resolved_model === catalogDefault.resolved_model)
    : undefined;
  const resolvedName = twin ? modelName(twin.display_name)
    : catalogDefault?.value === "default" ? (catalogDefault.resolved_model ? modelShortName(catalogDefault.resolved_model) : undefined)
    : catalogDefault ? modelName(catalogDefault.display_name) : undefined;
  const modelValue = defaultSelected ? resolvedName ?? t("controls.modelDefault") : modelName(selected?.display_name ?? session.model ?? "");
  const effort = session.effort ?? selected?.default_effort ?? null;
  const effortValue = effort === null ? t("controls.effortDefault") : effortName(effort);
  const hasEffort = !selected || selected.supported_efforts.length > 0;
  const summary = hasEffort ? t("composer.settings.summary", { model: modelValue, effort: effortValue }) : `${t("controls.model")}: ${modelValue}`;
  const rows: ModelRow[] = [
    { value: null, name: t("composer.settings.defaultModel"), resolvedName, checked: defaultSelected },
    ...models.filter(m => m !== catalogDefault).map(m => ({ value: m.value, name: modelName(m.display_name), checked: m === selected })),
  ];
  if (session.model !== null && !defaultSelected && !selected) {
    rows.push({ value: session.model, name: modelValue, checked: true });
  }
  function pickModel(value: string | null) {
    const offered = models.find(model => model.value === value);
    if (value !== session.model || value === null) {
      const preserved = session.effort !== null && offered?.supported_efforts.includes(session.effort) ? session.effort : null;
      save(value, preserved);
    }
    setOpen(false);
    anchor.current?.focus({ preventScroll: true });
  }
  return <>
    <Tooltip content={summary}>
      <button ref={anchor} type="button" className="btn btn-ghost btn-xs cchip cchip-model" aria-label={summary}
        aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(o => !o)}>
        <span className="cchip-model-name">{modelValue}</span>
        {hasEffort ? <span className="cchip-effort-value">{effortValue}</span> : null}
        <Icon name="chevd" size={12} />
      </button>
    </Tooltip>
    {open ? <Menu role="dialog" className="composer-model-menu" anchor={anchor.current ?? undefined} placement="above" align="end"
      label={t("composer.settings.label")} onClose={() => setOpen(false)} items={[{ kind: "custom", node:
        <ModelPicker rows={rows} efforts={selected?.supported_efforts ?? []} effort={session.effort}
          nameEffort={effortName} onModel={pickModel} onEffort={value => save(session.model, value)} />,
      }]} /> : null}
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
