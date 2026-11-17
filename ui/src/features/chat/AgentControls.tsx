import { useEffect, useRef, useState } from "react";
import type { AgentModel } from "../../bindings/AgentModel";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";

function ControlChip({ label, value, caption, title, warning, items, disabled = false }: {
  label: string; value: string; caption?: string; title?: string; warning?: boolean; items: MenuItem[]; disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  return <>
    <button ref={anchor} type="button" className={`cchip${warning ? " context-warning" : ""}`} disabled={disabled}
      aria-label={`${label}: ${value}`} title={title} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(o => !o)}>
      <span>{caption ?? `${label}: ${value}`}</span><Icon name="chevd" size={12} />
    </button>
    {open ? <Menu items={items} anchor={anchor.current ?? undefined} placement="above" label={label} onClose={() => setOpen(false)} /> : null}
  </>;
}

/** S-MD-1: live catalogs, with saved values visible while a process is stopped or starting. */
export function ModelChips({ session }: { session: Session }) {
  const api = useApi();
  const t = useT();
  const [catalog, setCatalog] = useState<{ id: string; models: AgentModel[] }>({ id: session.id, models: [] });
  useEffect(() => {
    let active = true;
    let reported = false;
    const off = api.on("models-changed", e => {
      if (e.session_id === session.id) { reported = true; setCatalog({ id: session.id, models: e.models }); }
    });
    void api.sessionModels(session.id).then(models => {
      if (active && !reported) setCatalog({ id: session.id, models });
    }).catch(e => { if (active) flash(errorText(e)); });
    return () => { active = false; off(); };
  }, [api, session.id]);
  const models = catalog.id === session.id ? catalog.models : [];
  const selected = models.find(m => session.model === null ? m.is_default : m.value === session.model);
  const save = (model: string | null, effort: string | null) => void api.sessionSetModelSettings(session.id, model, effort).catch(e => flash(errorText(e)));
  const defaultLabel = t("controls.default");
  return <>
    <ControlChip label={t("controls.model")} value={selected?.display_name ?? session.model ?? defaultLabel} items={[
      { kind: "head", label: t("controls.model") },
      { kind: "item", label: defaultLabel, checked: session.model === null, onSelect: () => save(null, null) },
      ...models.map((m): MenuItem => ({ kind: "item", label: m.display_name, checked: m.value === session.model,
        onSelect: () => save(m.value, session.effort !== null && m.supported_efforts.includes(session.effort) ? session.effort : null) })),
    ]} />
    {!selected || selected.supported_efforts.length > 0 ? <ControlChip label={t("controls.effort")} value={session.effort ?? defaultLabel} items={[
      { kind: "head", label: t("controls.effort") },
      { kind: "item", label: defaultLabel, checked: session.effort === null, onSelect: () => save(session.model, null) },
      ...(selected?.supported_efforts ?? []).map((effort): MenuItem => ({ kind: "item", label: effort, checked: session.effort === effort, onSelect: () => save(session.model, effort) })),
    ]} /> : null}
  </>;
}

/** S-CX-1, S-CX-2: last saved context plus the session's estimated reported cost. */
export function ContextChip({ session }: { session: Session }) {
  const api = useApi();
  const t = useT();
  const usage = session.context_usage;
  const percent = usage ? `${Math.round(usage.percent)}%` : t("controls.unknown");
  const cost = session.cost_usd === null ? t("controls.unknown") : `$${session.cost_usd.toFixed(2)}`;
  const title = t("controls.context.hint", { used: usage?.used_tokens ?? "—", max: usage?.max_tokens ?? "—", cost });
  return <ControlChip label={t("controls.context")} value={percent} caption={t("controls.context.chip", { percent })} title={title} warning={usage !== null && usage.percent >= 80} disabled={session.state !== "waiting_input"} items={[
    { kind: "head", label: t("controls.context") },
    { kind: "item", label: t("controls.compact"), onSelect: () => void api.sessionCompact(session.id).catch(e => flash(errorText(e))) },
  ]} />;
}
