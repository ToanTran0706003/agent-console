import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { AgentModel } from "../../bindings/AgentModel";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { composing } from "../../ui/hotkeys";
import { Menu } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { fold } from "../palette/search";
import { formatTokens } from "./TaskGroup";

const ULTRACODE = "ultracode";

function modelName(value: string) {
  return value.replace(/\s*\(recommended\)/gi, "").trim();
}

/** S-MD-1, as the core: a saved model is a row by its full id or one of its aliases; null is the default row. */
function offered(models: AgentModel[], model: string | null) {
  return models.find(m => model === null ? m.is_default : m.value === model || !!m.aliases?.includes(model));
}

type Entry = { kind: "model"; model: AgentModel } | { kind: "more"; count: number };

export function ModelPicker({ models, selected, status, older, onOlder, onModel, effortRow }: {
  models: AgentModel[];
  selected: AgentModel | undefined;
  status: string | null;
  older: boolean;
  onOlder: () => void;
  onModel: (model: AgentModel) => void;
  effortRow: ReactNode;
}) {
  const t = useT();
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const search = fold(query.trim());
  const matches = (m: AgentModel) => [m.display_name, m.value, ...(m.aliases ?? [])].some(text => fold(text).includes(search));
  // Searching reaches the older models without unfolding them.
  const folded = search ? [] : models.filter(m => m.older);
  const entries: Entry[] = search
    ? models.filter(matches).map(model => ({ kind: "model", model }))
    : [
        ...models.filter(m => !m.older).map(model => ({ kind: "model" as const, model })),
        ...(folded.length ? [{ kind: "more" as const, count: folded.length }] : []),
        ...(older ? folded.map(model => ({ kind: "model" as const, model })) : []),
      ];
  const checkedAt = entries.findIndex(e => e.kind === "model" && e.model === selected);
  const index = Math.min(activeIndex ?? Math.max(0, checkedAt), entries.length - 1);
  const active = entries[index];
  const activeId = active ? `${id}-${index}` : undefined;
  const choose = (entry: Entry) => entry.kind === "more" ? onOlder() : onModel(entry.model);

  useLayoutEffect(() => {
    const box = list.current;
    const row = activeId ? document.getElementById(activeId) : null;
    if (!box || !row) return;
    const bounds = box.getBoundingClientRect();
    const option = row.getBoundingClientRect();
    if (option.bottom > bounds.bottom) box.scrollTop += option.bottom - bounds.bottom;
    else if (option.top < bounds.top) box.scrollTop += option.top - bounds.top;
  }, [activeId]);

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
          if (entries.length) setActiveIndex((index + (event.key === "ArrowDown" ? 1 : -1) + entries.length) % entries.length);
        } else if (event.key === "Enter") {
          event.preventDefault();
          if (active) choose(active);
        }
      }}
    />
    <div ref={list} id={id} role="listbox" tabIndex={-1} aria-label={t("controls.model")} className="composer-model-list">
      {entries.map((entry, at) => entry.kind === "more" ? (
        <button
          type="button" key=":more" id={`${id}-${at}`} role="option" tabIndex={-1} aria-selected={false}
          data-active={at === index} data-open={older} className="menu-item composer-model-option composer-model-more"
          onMouseDown={event => event.preventDefault()} onClick={() => { setActiveIndex(at); onOlder(); }}
        >
          <span className="menu-label">{t("composer.settings.moreModels", { count: entry.count })}</span>
          <Icon name="chevd" size={12} />
        </button>
      ) : (
        <button
          type="button" key={entry.model.value} id={`${id}-${at}`} role="option" tabIndex={-1}
          aria-selected={entry.model === selected} data-active={at === index} className="menu-item composer-model-option"
          onMouseDown={event => event.preventDefault()} onClick={() => { setActiveIndex(at); onModel(entry.model); }}
        >
          <span className="menu-label">
            {modelName(entry.model.display_name)}
            {entry.model.is_default ? <> <span className="composer-model-tag">{t("composer.settings.defaultTag")}</span></> : null}
          </span>
          <span className="ck">{entry.model === selected ? <Icon name="check" size={15} /> : null}</span>
        </button>
      ))}
    </div>
    {status ?? (!entries.length && models.length) ? (
      <div role="status" className="composer-model-empty">{status ?? t("composer.settings.noModel")}</div>
    ) : null}
    {effortRow}
  </>;
}

/** S-MD-1: label first in a column as wide as its longest label, the model's own stops, then Fast and Ultracode. */
export function EffortRow({ efforts, effort, nameEffort, onEffort, fast, onFast, ultracode, onUltracode }: {
  efforts: string[];
  effort: string | null;
  nameEffort: (value: string) => string;
  onEffort: (value: string) => void;
  fast: boolean | null;
  onFast: () => void;
  ultracode: boolean | null;
  onUltracode: () => void;
}) {
  const t = useT();
  // Ultracode runs xhigh: the thumb sits there, dimmed.
  const index = efforts.indexOf(ultracode ? "xhigh" : effort ?? "");
  const unset = index < 0;
  const label = ultracode ? t("composer.settings.ultracode") : unset ? t("composer.settings.defaultModel") : nameEffort(efforts[index]!);
  const labels = [...efforts.map(nameEffort), ...(unset ? [label] : []), ...(ultracode !== null ? [t("composer.settings.ultracode")] : [])];
  function select(at: number) {
    const next = Math.min(efforts.length - 1, Math.max(0, at));
    if (next !== index || ultracode) onEffort(efforts[next]!);
  }
  return (
    <div className="composer-effort">
      <span className="composer-effort-label">
        {labels.map(text => <span key={text} aria-hidden="true">{text}</span>)}
        <span data-current="">{label}</span>
      </span>
      <div className={`composer-effort-slider${ultracode ? " composer-effort-dimmed" : ""}`}>
        <div className="composer-effort-dots" aria-hidden="true">
          {efforts.map(stop => <span key={stop} />)}
        </div>
        <input
          type="range" min={0} max={efforts.length - 1} step={1} value={Math.max(0, index)}
          data-unset={unset ? "true" : undefined}
          aria-label={t("controls.effort")} aria-valuetext={label}
          onChange={event => select(event.currentTarget.valueAsNumber)}
          // a click on the stop a hidden thumb rests on changes nothing, so it picks that stop here
          onPointerUp={event => { if (unset) select(event.currentTarget.valueAsNumber); }}
          onKeyDown={event => {
            if (composing(event)) return;
            const { key } = event;
            const next = key === "ArrowLeft" || key === "ArrowDown" || key === "PageDown" ? index - 1
              : key === "ArrowRight" || key === "ArrowUp" || key === "PageUp" ? (unset ? 0 : index + 1)
              : key === "Home" ? 0 : key === "End" ? efforts.length - 1 : null;
            if (next === null) return;
            event.preventDefault();
            select(next);
          }}
        />
      </div>
      {fast !== null ? (
        <Tooltip content={t("composer.settings.fastHint")}>
          <button type="button" className="btn btn-outline btn-xs composer-effort-toggle" aria-pressed={fast} onClick={onFast}>
            <Icon name="zap" size={12} />{t("composer.settings.fast")}
          </button>
        </Tooltip>
      ) : null}
      {ultracode !== null ? (
        <Tooltip content={t("composer.settings.ultracodeHint")}>
          <button type="button" className="btn btn-outline btn-xs composer-effort-toggle" aria-pressed={ultracode} onClick={onUltracode}>
            {t("composer.settings.ultracode")}
          </button>
        </Tooltip>
      ) : null}
    </div>
  );
}

const LIVE_STATES: Session["state"][] = ["starting", "working", "needs_permission", "waiting_input"];

/** S-MD-1: the agent's own models, effort, Fast and Ultracode; saved values show while a process is stopped or starting. */
export function ModelChips({ session }: { session: Session }) {
  const api = useApi();
  const t = useT();
  const [catalog, setCatalog] = useState<{ id: string; models: AgentModel[] }>({ id: session.id, models: [] });
  const [open, setOpen] = useState(false);
  const [older, setOlder] = useState<boolean | null>(null);
  const anchor = useRef<HTMLButtonElement>(null);
  // The effort Ultracode replaced, so turning it off brings it back.
  const beforeUltracode = useRef<string | null>(null);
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
  const selected = offered(models, session.model);
  const save = (model: string | null, effort: string | null) => void api.sessionSetModelSettings(session.id, model, effort).catch(e => flash(describeError(e)));
  const effortName = (value: string) => {
    switch (value) {
      case "none": case "minimal": case "low": case "medium": case "high": case "xhigh": case "max": case "ultra":
        return t(`p4.effort.${value}`);
      default: return value;
    }
  };
  const ultracode = session.effort === ULTRACODE;
  const efforts = selected?.supported_efforts ?? [];
  const effort = session.effort ?? selected?.default_effort ?? null;
  const effortValue = !selected || efforts.length ? (ultracode ? t("composer.settings.ultracode") : effort && effortName(effort)) : null;
  const fast = session.fast === true && (!selected || !!selected.supports_fast);
  const modelValue = selected ? modelName(selected.display_name)
    : session.model !== null ? modelName(session.model) : t("controls.modelDefault");
  const summary = (effortValue ? t("composer.settings.summary", { model: modelValue, effort: effortValue }) : `${t("controls.model")}: ${modelValue}`)
    + (fast ? `; ${t("composer.settings.fast")}` : "");
  const status = models.length ? null
    : t(LIVE_STATES.includes(session.state) ? "composer.settings.loading" : "composer.settings.asleep");
  function pickModel(model: AgentModel) {
    if (model === selected) return;
    const kept = session.effort !== null && (model.supported_efforts.includes(session.effort) || (ultracode && !!model.supports_ultracode));
    save(model.value, kept ? session.effort : null);
  }
  function toggleUltracode() {
    if (!ultracode) {
      beforeUltracode.current = session.effort;
      save(session.model, ULTRACODE);
      return;
    }
    const back = beforeUltracode.current;
    save(session.model, back !== null && efforts.includes(back) ? back : "xhigh");
  }
  const toggleFast = () => void api.sessionSetFast(session.id, !fast).catch(e => flash(describeError(e)));
  return <>
    <Tooltip content={summary}>
      <button ref={anchor} type="button" className="btn btn-ghost btn-xs cchip cchip-model" aria-label={summary}
        aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(o => !o)}>
        <span className="cchip-model-name">{modelValue}</span>
        {effortValue ? <span className="cchip-effort-value">{` · ${effortValue}`}</span> : null}
        {fast ? <span className="cchip-effort-value">{` · ${t("composer.settings.fast")}`}</span> : null}
        <Icon name="chevd" size={12} />
      </button>
    </Tooltip>
    {open ? <Menu role="dialog" className="composer-model-menu" anchor={anchor.current ?? undefined} placement="above" align="end"
      label={t("composer.settings.label")} onClose={() => setOpen(false)} items={[{ kind: "custom", node:
        <ModelPicker models={models} selected={selected} status={status} onModel={pickModel}
          older={older ?? !!selected?.older} onOlder={() => setOlder(!(older ?? !!selected?.older))}
          effortRow={efforts.length ? <EffortRow efforts={efforts} effort={effort} nameEffort={effortName}
            onEffort={value => save(session.model, value)}
            fast={selected?.supports_fast ? fast : null} onFast={toggleFast}
            ultracode={selected?.supports_ultracode ? ultracode : null} onUltracode={toggleUltracode} /> : null} />,
      }]} /> : null}
  </>;
}

/** S-CX-1: the last saved context reading, visible while the agent works too. */
export function ContextRing({ usage }: { usage: Session["context_usage"] }) {
  const t = useT();
  const language = useUi(s => s.language);
  if (!usage || usage.max_tokens <= 0) return null;
  const percent = usage.used_tokens / usage.max_tokens * 100;
  const fill = Math.min(100, Math.max(0, percent));
  const label = t("controls.context.percent", { percent: Math.round(percent) });
  const warning = percent >= 80 ? " context-warning" : "";
  return (
    <Tooltip content={
      <div className={`composer-context-details${warning}`}>
        <span>{t("controls.context.total", { used: formatTokens(usage.used_tokens, language), max: formatTokens(usage.max_tokens, language) })}</span>
        <progress aria-label={t("controls.context")} value={fill} max={100} />
      </div>
    }>
      <button type="button" className={`btn btn-ghost btn-xs composer-context-ring${warning}`}
        aria-label={label}>
        <span className="context-percent" aria-hidden="true">{label}</span>
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" strokeWidth="2" aria-hidden="true">
          <circle className="composer-context-track" cx="8" cy="8" r="7" />
          {fill > 0 ? <circle cx="8" cy="8" r="7" stroke="currentColor" pathLength="100"
            strokeDasharray={`${fill} 100`} strokeLinecap="round" transform="rotate(-90 8 8)" /> : null}
        </svg>
      </button>
    </Tooltip>
  );
}
