import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { ShortcutsSettings } from "../../../../bindings/ShortcutsSettings";
import { useT } from "../../../../i18n";
import { errorText } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { Icon } from "../../../../ui/Icon";
import { Tooltip } from "../../../../ui/Tooltip";
import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import { Segmented } from "../../primitives/Segmented";
import type { SectionProps } from "../../controls";
import { useSettingsBlock } from "../../useSettingsBlock";
import { comboIdentity, conflictingActions, effectiveBindings, recordedCombo, shortcutActions, type ShortcutAction } from "./actions";
import { composing } from "../../../../ui/hotkeys";
import "./shortcuts.css";

type Filter = "all" | "modified" | "unassigned" | "conflicts";
type Recording = { id: string; index: number };

const arrowGlyphs: Record<string, string> = { arrowup: "↑", arrowdown: "↓", arrowleft: "←", arrowright: "→" };
const displayCombo = (combo: string) => combo.split("+").map(key => arrowGlyphs[key.toLowerCase()] ?? key).join("+");

export function ShortcutsSection({ visible }: SectionProps) {
  const t = useT();
  const [block, patch] = useSettingsBlock("shortcuts");
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [recording, setRecording] = useState<Recording | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [pending, setPending] = useState(false);
  const saving = useRef(false);
  const root = useRef<HTMLDivElement>(null);

  async function commit(id: string, edit: (current: ShortcutsSettings) => ShortcutsSettings): Promise<boolean> {
    if (saving.current) return false;
    saving.current = true;
    setPending(true);
    try {
      // Whole-block writes retain overrides/policy received since the last render.
      await patch(edit(useSettings.getState().settings?.shortcuts ?? block));
      setErrors(current => ({ ...current, [id]: "" }));
      setRecording(null);
      return true;
    } catch (error) {
      setErrors(current => ({ ...current, [id]: errorText(error) }));
      return false;
    } finally { saving.current = false; setPending(false); }
  }

  useLayoutEffect(() => {
    const reveal = () => { setFilter("all"); setQuery(""); };
    const element = root.current;
    element?.addEventListener("settings-target-reveal", reveal);
    return () => element?.removeEventListener("settings-target-reveal", reveal);
  }, []);

  useLayoutEffect(() => {
    if (!recording) return;
    const action = shortcutActions.find(action => action.id === recording.id)!;
    const keydown = (event: KeyboardEvent) => {
      if (composing(event)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        setRecording(null);
        setErrors(current => ({ ...current, [action.id]: "" }));
        return;
      }
      if (saving.current || event.repeat) return;
      if (event.key === "Backspace" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
        void commit(action.id, current => ({ ...current, bindings: { ...current.bindings, [action.id]: [] } }));
        return;
      }
      const combo = recordedCombo(event);
      if (combo === null) return;
      if (!combo) { setErrors(current => ({ ...current, [action.id]: t("settings.k.reserved") })); return; }
      const current = useSettings.getState().settings?.shortcuts ?? block;
      const conflicts = conflictingActions(action, [combo], current.bindings);
      if (effectiveBindings(action, current.bindings).some((value, index) => index !== recording.index && comboIdentity(value) === comboIdentity(combo))) conflicts.push(action);
      if (conflicts.length) {
        setErrors(old => ({ ...old, [action.id]: t("settings.k.usedBy", { actions: conflicts.map(other => t(other.labelKey)).join(", ") }) }));
        return;
      }
      void commit(action.id, latest => {
        const bindings = { ...latest.bindings };
        const combos = [...effectiveBindings(action, bindings)];
        combos[recording.index] = combo;
        if (combos.length === action.defaults.length && combos.every((value, index) => comboIdentity(value) === comboIdentity(action.defaults[index]!))) delete bindings[action.id];
        else bindings[action.id] = combos;
        return { ...latest, bindings };
      });
    };
    window.addEventListener("keydown", keydown, true);
    return () => window.removeEventListener("keydown", keydown, true);
  });

  const rows = shortcutActions.map(action => {
    const combos = effectiveBindings(action, block.bindings);
    const modified = block.bindings[action.id] !== undefined;
    const conflicts = conflictingActions(action, combos, block.bindings);
    const search = [t(action.labelKey), action.id, t(`settings.k.group.${action.group}`), ...action.keywords, ...combos].join(" ").toLocaleLowerCase();
    const matches = visible(action.rowId) && search.includes(query.trim().toLocaleLowerCase()) && (filter === "all" || filter === "modified" && modified || filter === "unassigned" && !combos.length || filter === "conflicts" && !!conflicts.length);
    return { action, combos, modified, conflicts, matches };
  });

  function controls(action: ShortcutAction, combos: string[], modified: boolean): ReactNode {
    const armed = recording?.id === action.id;
    const label = t(action.labelKey);
    const begin = (index: number) => {
      setRecording({ id: action.id, index });
      setErrors(current => ({ ...current, [action.id]: "" }));
    };
    if (action.fixed) return <div className="shortcuts-controls">
      <div className="shortcuts-combos" aria-label={t("settings.k.bindingsFor", { action: label })}>
        {combos.map(combo => <kbd key={combo} className="kbd shortcuts-combo">{displayCombo(combo)}</kbd>)}
      </div>
    </div>;
    return <div className="shortcuts-controls">
      <div className="shortcuts-combos" aria-label={t("settings.k.bindingsFor", { action: label })}>
        {combos.length ? combos.map((combo, index) => <Tooltip key={`${index}-${combo}`} content={t("settings.k.editBinding", { action: label, combo })}><button type="button" className="btn btn-ghost btn-xs shortcuts-combo-trigger" disabled={pending} aria-label={t("settings.k.editBinding", { action: label, combo })} onClick={() => begin(index)}><kbd className="kbd shortcuts-combo">{displayCombo(combo)}</kbd></button></Tooltip>) : <span className="shortcuts-unassigned">{t("settings.k.unassigned")}</span>}
      </div>
      <Tooltip content={armed ? t("settings.k.recordingHelp") : t("settings.k.changeFor", { action: label })}><button type="button" className="btn btn-outline btn-xs shortcuts-change" aria-label={t("settings.k.changeFor", { action: label })} aria-pressed={armed} data-settings-key-recorder={armed ? "armed" : undefined} aria-describedby={armed || errors[action.id] ? `shortcut-detail-${action.id}` : undefined} aria-busy={pending && armed} disabled={pending} onClick={() => begin(0)}><span className="shortcuts-ellipsis">{t(armed ? "settings.k.listening" : "settings.k.change")}</span></button></Tooltip>
      <span className="shortcuts-reset-slot">{modified && <Tooltip content={t("settings.k.resetFor", { action: label })}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("settings.k.resetFor", { action: label })} disabled={pending} onClick={() => void commit(action.id, current => { const bindings = { ...current.bindings }; delete bindings[action.id]; return { ...current, bindings }; })}><Icon name="undo" size={12} /></button></Tooltip>}</span>
      <Tooltip content={t("settings.k.disableFor", { action: label })}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("settings.k.disableFor", { action: label })} disabled={pending || !combos.length} onClick={() => void commit(action.id, current => ({ ...current, bindings: { ...current.bindings, [action.id]: [] } }))}><Icon name="x" size={12} /></button></Tooltip>
    </div>;
  }

  function detail(action: ShortcutAction, conflicts: ShortcutAction[]) {
    const error = errors[action.id] || (conflicts.length ? t("settings.k.usedBy", { actions: conflicts.map(other => t(other.labelKey)).join(", ") }) : "");
    return <div id={`shortcut-detail-${action.id}`}>
      {error && <p role="alert" className="settings-error shortcuts-error"><Icon name="alert" size={12} />{error}</p>}
      {recording?.id === action.id && <p className="settings-description" role="status">{t("settings.k.recordingHelp")}</p>}
    </div>;
  }

  return <div ref={root} className="shortcuts-pane">
    <SettingsGroup><SettingsRow id="terminal-shortcut-policy" label={t("settings.k.terminalPolicy")} description={t("settings.k.terminalDescription")} error={errors.policy}>
      <Segmented label={t("settings.k.terminalPolicy")} value={block.terminal_policy} disabled={pending} options={[{ value: "app_first", label: t("settings.k.appFirst") }, { value: "terminal_first", label: t("settings.k.terminalFirst") }]} onChange={value => void commit("policy", current => ({ ...current, terminal_policy: value }))} />
    </SettingsRow></SettingsGroup>
    <div className="shortcuts-filters">
      <label htmlFor="shortcut-filter-search" className="settings-description">{t("settings.k.find")}</label>
      <input id="shortcut-filter-search" className="input" type="search" aria-label={t("settings.k.find")} placeholder={t("settings.k.searchPlaceholder")} value={query} onChange={event => { setQuery(event.target.value); setRecording(null); }} />
      <Segmented label={t("settings.k.statusFilters")} value={filter} options={(["all", "modified", "unassigned", "conflicts"] as const).map(value => ({ value, label: t(`settings.k.filter.${value}`) }))} onChange={value => { setFilter(value); setRecording(null); }} />
    </div>
    {(["global", "chat", "panes", "agents"] as const).map(group => <div key={group} hidden={!rows.some(row => row.action.group === group && row.matches)}>
      <SettingsGroup title={t(`settings.k.group.${group}`)}>
        {group === "agents" ? rows.filter(row => row.action.group === group).map(({ action, combos, modified, conflicts, matches }) => <div key={action.id} hidden={!matches} data-row={action.rowId} data-settings-section={action.rowId} data-settings-search-title={t(action.labelKey)} className="row shortcuts-agent-row"><span className="shortcuts-label">{t(action.labelKey)}</span><div>{controls(action, combos, modified)}{detail(action, conflicts)}</div></div>) : <table className="settings-shortcuts" aria-label={t(`settings.k.group.${group}`)}><tbody>
          {rows.filter(row => row.action.group === group).map(({ action, combos, modified, conflicts, matches }) => <tr key={action.id} hidden={!matches} data-row={action.rowId} data-settings-section={action.rowId} data-settings-search-title={t(action.labelKey)}><th scope="row"><span className="shortcuts-label">{t(action.labelKey)}</span></th><td>{controls(action, combos, modified)}{detail(action, conflicts)}</td></tr>)}
        </tbody></table>}
      </SettingsGroup>
    </div>)}
    {!rows.some(row => row.matches) && <p className="settings-description" role="status">{t("settings.k.noMatches")}</p>}
  </div>;
}

export const pane = {
  id: "shortcuts", group: "interface", icon: "keyboard", order: 4,
  titleKey: "settings.section.shortcuts", descKey: "settings.pane.shortcuts.description",
  entries: [
    { id: "terminal-shortcut-policy", titleKey: "settings.k.terminalPolicy", keywords: ["terminal shortcuts policy", "ưu tiên phím tắt", "app first terminal first"] },
    ...shortcutActions.map(action => ({ id: action.rowId, titleKey: action.labelKey, keywords: action.keywords })),
  ],
  Component: props => <ShortcutsSection {...props} />,
} satisfies SettingsPane;
