import { ErrorMessage } from "../../../../ui/ErrorState";
import { Fragment, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { requireSettingsOnline, saveSettings, settingsSaveError } from "../../saveSettings";
import type { KeybindingsReload } from "../../../../bindings/KeybindingsReload";
import { useApi } from "../../../../ipc/context";
import type { ShortcutsSettings } from "../../../../bindings/ShortcutsSettings";
import { useT } from "../../../../i18n";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { Icon } from "../../../../ui/Icon";
import { Tooltip } from "../../../../ui/Tooltip";
import type { SettingsPane } from "../../../../features/settings/registry";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import type { SectionProps } from "../../../../features/settings/controls";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { comboIdentity, conflictingActions, displayCombo, effectiveBindings, recordedCombo, shortcutActions, type ShortcutAction } from "./actions";
import { composing } from "../../../../ui/hotkeys";
import { capSettingsQuery, fold } from "../../../../features/settings/filter";
import "./shortcuts.css";

type Filter = "all" | "modified" | "unassigned" | "conflicts";
type Recording = { id: string; index: number; original: string };

export function keybindingMessage(text: string, t: ReturnType<typeof useT>): string {
  const prefixes = [
    ["unknown shortcut action: ", "unknownAction"],
    ["invalid shortcut combo: ", "invalidCombo"],
    ["could not read keybindings file: ", "readError"],
    ["could not parse keybindings file: ", "parseError"],
  ] as const;
  for (const [prefix, key] of prefixes) {
    if (text.startsWith(prefix)) return t(`settings.k.file.message.${key}`);
  }
  const messages: Record<string, string> = {
    "bindings must be an array of shortcut strings": "bindingsArray",
    "bindings must be an object": "bindingsObject",
    "terminal_policy must be app_first or terminal_first": "terminalPolicy",
    "keybindings file must contain a JSON object": "jsonObject",
    "keybindings file is larger than 256 KiB": "tooLarge",
  };
  const key = Object.hasOwn(messages, text) ? messages[text] : undefined;
  return key ? t(`settings.k.file.message.${key}`) : text;
}

export function parentFolder(path: string): string {
  const index = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  if (index < 0) return ".";
  // Keep the separator for filesystem roots, including Windows drive roots.
  return path.slice(0, index === 0 || index === 2 && path[1] === ":" ? index + 1 : index);
}

export function ShortcutsSection({ visible, next }: SectionProps) {
  const t = useT();
  const api = useApi();
  const [filePath, setFilePath] = useState<string | null>(null);
  const [pathFailed, setPathFailed] = useState(false);
  const [fileError, setFileError] = useState<DescribedError | string | null>(null);
  const showFileError = (e: unknown) => {
    const error = describeError(e);
    const title = keybindingMessage(error.detail, t);
    setFileError(title === error.detail ? error : { ...error, title });
  };
  const [reloadResult, setReloadResult] = useState<KeybindingsReload | null>(null);
  const [reloading, setReloading] = useState(false);
  const reloadButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    let mounted = true;
    void api.keybindingsPath().then(path => { if (mounted) setFilePath(path); }, error => {
      if (mounted) { setPathFailed(true); showFileError(error); }
    });
    return () => { mounted = false; };
  }, [api]);

  async function openFile(reveal: boolean) {
    if (!filePath) return;
    setFileError(null);
    try {
      if (reveal) await api.openFolder(parentFolder(filePath));
      else await api.openInEditor(filePath);
    } catch (error) { showFileError(error); }
  }

  async function reloadFile() {
    setReloadResult(null);
    setFileError(null);
    setReloading(true);
    try {
      if (next) requireSettingsOnline();
      setReloadResult(await api.keybindingsReload());
    } catch (error) {
      if (next && !navigator.onLine) setFileError(t("next.settings.offline"));
      else showFileError(error);
    }
    finally { setReloading(false); }
  }

  // A disabled native button may lose focus in the desktop webview.
  const restoreReloadFocus = useRef(false);
  useLayoutEffect(() => {
    if (!reloading && restoreReloadFocus.current) {
      reloadButton.current?.focus();
      restoreReloadFocus.current = false;
    }
  }, [reloading]);
  const [block, patch] = useSettingsBlock("shortcuts");
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [recording, setRecording] = useState<Recording | null>(null);
  // the numbered row (session-number, tab-number) whose nine slots are open
  const [numberSlotsOpen, setNumberSlotsOpen] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const [pending, setPending] = useState(false);
  const saving = useRef(false);
  const root = useRef<HTMLDivElement>(null);
  const recordedAction = shortcutActions.find(action => action.id === recording?.id);
  const changed = next && recordedAction && !pending && recording?.original !== JSON.stringify(effectiveBindings(recordedAction, block.bindings));

  async function commit(id: string, edit: (current: ShortcutsSettings) => ShortcutsSettings): Promise<boolean> {
    if (saving.current) return false;
    saving.current = true;
    setPending(true);
    try {
      // Whole-block writes retain overrides/policy received since the last render.
      const shortcuts = edit(useSettings.getState().settings?.shortcuts ?? block);
      if (next) await saveSettings(api, { shortcuts });
      else await patch(shortcuts);
      setErrors(current => ({ ...current, [id]: "" }));
      setRecording(null);
      return true;
    } catch (error) {
      setErrors(current => ({ ...current, [id]: next ? settingsSaveError(error) : describeError(error) }));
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
    if (!recording && !numberSlotsOpen) return;
    const keydown = (event: KeyboardEvent) => {
      if (composing(event)) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        if (numberSlotsOpen) root.current?.querySelector<HTMLButtonElement>('.shortcuts-change[aria-expanded="true"]')?.focus();
        setRecording(null);
        setNumberSlotsOpen(null);
        if (recording) setErrors(current => ({ ...current, [recording.id]: "" }));
        return;
      }
      if (!recording) return;
      const action = shortcutActions.find(action => action.id === recording.id)!;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (saving.current || changed || event.repeat) return;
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
    const modified = combos.length !== action.defaults.length || combos.some((combo, index) => comboIdentity(combo) !== comboIdentity(action.defaults[index]!));
    const conflicts = conflictingActions(action, combos, block.bindings);
    const search = fold([t(action.labelKey), action.id, t(`settings.k.group.${action.group}`), ...action.keywords, ...combos, ...combos.map(displayCombo)].join(" "));
    const matches = visible(action.rowId) && search.includes(fold(query.trim())) && (filter === "all" || filter === "modified" && modified || filter === "unassigned" && !combos.length || filter === "conflicts" && !!conflicts.length);
    return { action, combos, modified, conflicts, matches };
  });

  function controls(action: ShortcutAction, combos: string[], modified: boolean, conflicts: ShortcutAction[]): ReactNode {
    const slotBased = action.defaults.length > 1;
    const armed = recording?.id === action.id;
    const adding = armed && recording.index === combos.length;
    const numbered = action.defaults.length === 9;
    const compact = numbered && !modified && numberSlotsOpen !== action.id && !armed;
    const label = t(action.labelKey);
    const begin = (index: number) => {
      setRecording({ id: action.id, index, original: JSON.stringify(combos) });
      setErrors(current => ({ ...current, [action.id]: "" }));
    };
    if (action.fixed) return <><td>
      <div className="shortcuts-combos" aria-label={t("settings.k.bindingsFor", { action: label })}>
        {combos.map(combo => <kbd key={combo} className="kbd shortcuts-combo"><span className="shortcuts-combo-text">{displayCombo(combo)}</span></kbd>)}
        {marker(action, combos, modified)}
      </div>
      {detail(action, conflicts)}
    </td><td /></>;
    return <><td>
      <div className="shortcuts-combos" aria-label={t("settings.k.bindingsFor", { action: label })}>
        {compact ? <kbd className="kbd shortcuts-combo shortcuts-number-range">{t("settings.look16.numberRange", { first: displayCombo(action.defaults[0]!), last: displayCombo(action.defaults[8]!) })}</kbd> : combos.length ? combos.map((combo, index) => <div key={`${index}-${combo}`} className="shortcuts-binding"><Tooltip content={t("settings.k.editBinding", { action: label, combo })}><button type="button" className="btn btn-ghost btn-xs shortcuts-combo-trigger" disabled={pending} aria-label={t("settings.k.editBinding", { action: label, combo })} onClick={() => begin(index)}><kbd className="kbd shortcuts-combo"><span className="shortcuts-combo-text">{displayCombo(combo)}</span></kbd></button></Tooltip>{!slotBased && <Tooltip content={t("settings.k.removeBinding", { action: label, combo })}><button type="button" className="btn btn-ghost btn-icon-xs shortcuts-remove" disabled={pending} aria-label={t("settings.k.removeBinding", { action: label, combo })} onClick={() => void commit(action.id, current => ({ ...current, bindings: { ...current.bindings, [action.id]: effectiveBindings(action, current.bindings).filter((_, slot) => slot !== index) } }))}><Icon name="x" size={12} /></button></Tooltip>}</div>) : <span className="shortcuts-unassigned">{t("settings.k.unassigned")}</span>}
        {marker(action, combos, modified)}
        {!combos.length && action.defaults.length > 0 && <Tooltip content={t("settings.k.enableFor", { action: label })}><button type="button" className="btn btn-outline btn-xs shortcuts-enable" aria-label={t("settings.k.enableFor", { action: label })} disabled={pending} onClick={() => void commit(action.id, current => { const bindings = { ...current.bindings }; delete bindings[action.id]; return { ...current, bindings }; })}>{t("settings.k.enable")}</button></Tooltip>}
      </div>
      {detail(action, conflicts)}
    </td><td><div className="shortcuts-row-actions">
      {!slotBased && <Tooltip content={t("settings.k.addBinding", { action: label })}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("settings.k.addBinding", { action: label })} aria-pressed={adding} data-settings-key-recorder={adding ? "armed" : undefined} disabled={pending} onClick={() => begin(combos.length)}><Icon name="plus" size={12} /></button></Tooltip>}
      <Tooltip content={armed ? t("settings.k.recordingHelp") : t("settings.look16.edit")}><button type="button" className="btn btn-ghost btn-icon-xs shortcuts-change" aria-label={t("settings.k.changeFor", { action: label })} aria-expanded={numbered ? numberSlotsOpen === action.id : undefined} aria-pressed={armed} data-settings-key-recorder={armed ? "armed" : undefined} aria-describedby={armed || errors[action.id] ? `shortcut-detail-${action.id}` : undefined} aria-busy={pending && armed} disabled={pending} onClick={() => numbered ? setNumberSlotsOpen(action.id) : begin(0)}><svg className="i s12" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m16 3 5 5L8 21H3v-5Z" /><path d="m14 5 5 5" /></svg></button></Tooltip>
      <span className="shortcuts-reset-slot">{modified && <Tooltip content={t("settings.k.resetFor", { action: label })}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("settings.k.resetFor", { action: label })} disabled={pending} onClick={() => void commit(action.id, current => { const bindings = { ...current.bindings }; delete bindings[action.id]; return { ...current, bindings }; })}><Icon name="undo" size={12} /></button></Tooltip>}</span>
      {combos.length > 0 && <Tooltip content={t("settings.k.disable")}><button type="button" className="btn btn-ghost btn-icon-xs shortcuts-disable" aria-label={t("settings.k.disableFor", { action: label })} disabled={pending} onClick={() => void commit(action.id, current => ({ ...current, bindings: { ...current.bindings, [action.id]: [] } }))}><Icon name="ban" size={16} /></button></Tooltip>}
    </div></td></>;
  }

  function detail(action: ShortcutAction, conflicts: ShortcutAction[]) {
    const error = (changed && recording?.id === action.id ? t("next.settings.conflict") : errors[action.id]) || (conflicts.length ? t("settings.k.usedBy", { actions: conflicts.map(other => t(other.labelKey)).join(", ") }) : "");
    return <div id={`shortcut-detail-${action.id}`}>
      {error && <div role="alert" className="settings-error shortcuts-error"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}
      {recording?.id === action.id && <p className="settings-description" role="status">{t("settings.k.recordingHelp")}</p>}
    </div>;
  }

  function marker(action: ShortcutAction, combos: string[], modified: boolean) {
    const disabled = !combos.length && action.defaults.length > 0;
    return <>{(disabled || modified) && <span className="badge badge-outline">{t(disabled ? "settings.k.disabled" : "settings.k.modified")}</span>}{action.fixed && <Tooltip content={t("settings.k.fixedDescription")}><span tabIndex={0} className="shortcuts-fixed">{t("settings.look16.fixed")}</span></Tooltip>}</>;
  }

  return <div ref={root} className="shortcuts-pane">
    <SettingsGroup><SettingsRow id="terminal-shortcut-policy" label={t("settings.k.terminalPolicy")} description={t("settings.k.terminalDescription")} error={errors.policy}>
      <Segmented label={t("settings.k.terminalPolicy")} value={block.terminal_policy} disabled={pending} options={[{ value: "app_first", label: t("settings.k.appFirst") }, { value: "terminal_first", label: t("settings.k.terminalFirst") }]} onChange={value => void commit("policy", current => ({ ...current, terminal_policy: value }))} />
    </SettingsRow></SettingsGroup>
    <div className="shortcuts-file">
      <p className="settings-description">{t("settings.k.file.description")}</p>
      {!pathFailed && <p className="shortcuts-file-path">{filePath ? filePath.match(/[^\\/]*[\\/]|[^\\/]+$/g)?.map((part, index) => <Fragment key={index}><span>{part}</span>{/[\\/]$/.test(part) && <wbr />}</Fragment>) : "\u00a0"}</p>}
      <div className="shortcuts-file-actions">
        <button type="button" className="btn btn-outline btn-xs" disabled={!filePath} onClick={() => void openFile(false)}><Icon name="file" size={14} />{t("settings.k.file.open")}</button>
        <button type="button" className="btn btn-outline btn-xs" disabled={!filePath} onClick={() => void openFile(true)}><Icon name="folder" size={14} />{t("settings.k.file.reveal")}</button>
        <button ref={reloadButton} type="button" className="btn btn-outline btn-xs" disabled={reloading} aria-busy={reloading} onClick={() => { restoreReloadFocus.current = true; void reloadFile(); }}><Icon name="refresh" size={14} />{t("settings.k.file.reload")}</button>
      </div>
      <div role="status" aria-live="polite" className="settings-description">
        {reloadResult && (reloadResult.invalid.length ? <><p>{t("settings.k.file.issues", { applied: reloadResult.applied, count: reloadResult.invalid.length })}</p><ul>{reloadResult.invalid.map((issue, index) => <li key={index}>{t("settings.k.file.issue", { action: issue.action ?? t("settings.k.file.file"), binding: issue.binding === null ? "" : t("settings.k.file.binding", { binding: issue.binding }), reason: keybindingMessage(issue.reason, t) })}</li>)}</ul></> : t("settings.k.file.success", { applied: reloadResult.applied }))}
      </div>
      {fileError && <div role="alert" className="settings-error shortcuts-error"><Icon name="alert" size={12} /><ErrorMessage error={fileError} /></div>}
    </div>
    <div className="shortcuts-filters">
      <label htmlFor="shortcut-filter-search" className="settings-description">{t("settings.k.find")}</label>
      <div className="shortcuts-search"><input id="shortcut-filter-search" className="input" type="search" aria-label={t("settings.k.find")} placeholder={t("settings.k.searchPlaceholder")} value={query} onChange={event => { setQuery(capSettingsQuery(event.target.value)); setRecording(null); }} /><span className="shortcuts-count" aria-live="polite">{rows.filter(row => row.matches).length}/{rows.length}</span>{query && <Tooltip content={t("settings.k.clearSearch")}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("settings.k.clearSearch")} onClick={() => { setQuery(""); setRecording(null); root.current?.querySelector<HTMLInputElement>("#shortcut-filter-search")?.focus(); }}><Icon name="x" size={12} /></button></Tooltip>}</div>
      <Segmented label={t("settings.k.statusFilters")} value={filter} options={(["all", "modified", "unassigned", "conflicts"] as const).map(value => ({ value, label: t(`settings.k.filter.${value}`) }))} onChange={value => { setFilter(value); setRecording(null); }} />
    </div>
    <table className="settings-shortcuts" aria-label={t("settings.section.shortcuts")}>
      <thead><tr><th scope="col"><span className="section-label">{t("settings.look16.command")}</span></th><th scope="col"><span className="section-label">{t("settings.look16.key")}</span></th><th scope="col"><span className="section-label sr-only">{t("settings.look16.actions")}</span></th></tr></thead>
      {(["global", "chat", "panes", "agents"] as const).map(group => <tbody key={group} hidden={!rows.some(row => row.action.group === group && row.matches)}>
        <tr className="shortcuts-group"><th scope="rowgroup" colSpan={3}><h3 className="section-label">{t(`settings.k.group.${group}`)}</h3></th></tr>
        {rows.filter(row => row.action.group === group).map(({ action, combos, modified, conflicts, matches }) => <tr key={action.id} hidden={!matches} data-row={action.rowId} data-settings-section={action.rowId} data-settings-search-title={t(action.labelKey)} data-local-escape={numberSlotsOpen === action.id ? true : undefined} onBlur={action.defaults.length === 9 ? event => {
          // Disabling a focused key can dispatch blur after the save promise settles.
          if (event.currentTarget.contains(event.relatedTarget) || !event.relatedTarget && event.target instanceof HTMLButtonElement && event.target.disabled) return;
          setNumberSlotsOpen(null);
          if (recording?.id === action.id) setRecording(null);
        } : undefined}><th scope="row"><span className="shortcuts-label">{t(action.labelKey)}</span></th>{controls(action, combos, modified, conflicts)}</tr>)}
      </tbody>)}
    </table>
    {!rows.some(row => row.matches) && <p className="settings-description" role="status">{t("settings.k.noMatches")}</p>}
  </div>;
}

export const pane = {
  id: "shortcuts", group: "app", icon: "keyboard", order: 3,
  titleKey: "settings.section.shortcuts", descKey: "settings.pane.shortcuts.description",
  entries: [
    { id: "terminal-shortcut-policy", titleKey: "settings.k.terminalPolicy", keywords: ["terminal shortcuts policy", "ưu tiên phím tắt", "app first terminal first"] },
    ...shortcutActions.map(action => ({ id: action.rowId, titleKey: action.labelKey, keywords: action.keywords })),
  ],
  Component: ShortcutsSection,
} satisfies SettingsPane;
