import { ErrorMessage } from "../../../../ui/ErrorState";
import { useEffect, useId, useRef, useState } from "react";
import { APP_NAME } from "../../../../app/constants";
import type { GeneralSettings } from "../../../../bindings/GeneralSettings";
import type { Language } from "../../../../bindings/Language";
import type { OpenIn } from "../../../../bindings/OpenIn";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import type { DescribedError } from "../../../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../../../ipc/seed";
import { useSettings } from "../../../../state/settings";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import type { PreferenceProps } from "../../../SettingsFields";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import type { SettingsPane } from "../../../settingsSections";
import { composing } from "../../../../ui/hotkeys";
import { useSettingsWriteError } from "../../saveSettings";
import { useSettingDraft } from "../../useSettingDraft";
import { useSettingsBlock } from "../../useSettingsBlock";
import "./general.css";

const MAX_APPS = 8;
/** Editors most people here have; any other app is a custom row. */
const PRESETS: OpenIn[] = [
  { id: "vscode", label: "VS Code", program: "code", args: ["{path}"] },
  { id: "cursor", label: "Cursor", program: "cursor", args: ["{path}"] },
  { id: "zed", label: "Zed", program: "zed", args: ["{path}"] },
];

const commandText = (app: OpenIn) => app.program ? [app.program, ...app.args.filter(arg => arg !== "{path}")]
  .map(token => /\s/.test(token) || !token ? `"${token}"` : token).join(" ") : "";

/** Double quotes group a token; backslashes in Windows paths stay literal. */
function commandTokens(command: string): string[] {
  const tokens: string[] = [];
  let token = "", quoted = false, started = false;
  for (const char of command.trim()) {
    if (char === '"') { quoted = !quoted; started = true; }
    else if (/\s/.test(char) && !quoted) {
      if (started) tokens.push(token);
      token = ""; started = false;
    } else { token += char; started = true; }
  }
  if (started) tokens.push(token);
  return tokens;
}

/** One app: name and command commit together on blur. */
function AppRow({ app, index, last, draft, next, onChange, onRemove, onMove }: { app: OpenIn; index: number; last: boolean; draft: boolean; next?: boolean; onChange(next: OpenIn): Promise<boolean>; onRemove(): void; onMove(delta: number): void }) {
  const t = useT();
  const api = useApi();
  const warningId = useId();
  const savedCommand = commandText(app);
  const nameDraft = useSettingDraft(app.label, !!next);
  const commandDraft = useSettingDraft(savedCommand, !!next);
  const { draft: label, setDraft: setLabel } = nameDraft;
  const { draft: program, setDraft: setProgram } = commandDraft;
  const conflict = nameDraft.conflict || commandDraft.conflict;
  const [invalid, setInvalid] = useState(false);
  const [commandFound, setCommandFound] = useState<boolean | null>(null);
  // S-SE-10: arguments are not part of the executable checked on PATH.
  useEffect(() => {
    let current = true;
    setCommandFound(null);
    const [command] = commandTokens(program);
    if (draft || !command) return;
    const timer = setTimeout(() => {
      void api.appCommandCheck(command).then(found => {
        if (current) setCommandFound(found);
      }, () => { if (current) setCommandFound(null); });
    }, 300);
    return () => { current = false; clearTimeout(timer); };
  }, [api, program, draft]);
  const commit = () => {
    if (conflict) return;
    const [executable, ...extra] = commandTokens(program);
    if (!label.trim() || !executable) { setInvalid(true); return; }
    setInvalid(false);
    if (!draft && label.trim() === app.label && program === savedCommand) return;
    const appEdit = { ...app, label: label.trim(), program: executable, args: [...extra, "{path}"] };
    const normalizedCommand = commandText(appEdit);
    const save = onChange(appEdit).then(ok => {
      if (ok && next) {
        setLabel(value => value === label ? appEdit.label : value);
        setProgram(value => value === program ? normalizedCommand : value);
      }
      return ok;
    });
    if (next) {
      void nameDraft.commit(appEdit.label, () => save);
      void commandDraft.commit(normalizedCommand, () => save);
    }
  };
  const onKeyDown = (field: typeof nameDraft) => (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (!next || composing(event)) return;
    if (event.key === "Escape" && field.dirty) { event.preventDefault(); field.reset(); setInvalid(false); }
    if (event.key === "Enter") { event.preventDefault(); commit(); }
  };
  const name = app.label || t("settings.e.newApp");
  return <li className="open-in-app">
    <input className="input" aria-label={t("settings.e.appName", { n: index + 1 })} placeholder={t("settings.e.appNamePlaceholder")} value={label} data-local-escape={next && nameDraft.dirty ? "" : undefined} onChange={e => setLabel(e.target.value)} onBlur={commit} onKeyDown={onKeyDown(nameDraft)} />
    <input className="input open-in-program" aria-label={t("settings.e.appCommand", { n: index + 1 })} aria-describedby={commandFound === false ? warningId : undefined} placeholder={t("settings.e.commandPlaceholder")} spellCheck={false} value={program} data-local-escape={next && commandDraft.dirty ? "" : undefined} onChange={e => setProgram(e.target.value)} onBlur={commit} onKeyDown={onKeyDown(commandDraft)} />
    <div className="open-in-row-actions">
      <Tooltip content={t("settings.e.moveUp", { app: name })}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("settings.e.moveUp", { app: name })} disabled={draft || index === 0} onClick={() => onMove(-1)}><Icon name="chevron-up" size={14} /></button></Tooltip>
      <Tooltip content={t("settings.e.moveDown", { app: name })}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("settings.e.moveDown", { app: name })} disabled={draft || last} onClick={() => onMove(1)}><Icon name="chevd" size={14} /></button></Tooltip>
      <Tooltip content={t("settings.e.remove", { app: name })}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("settings.e.remove", { app: name })} onClick={onRemove}><Icon name="trash" size={14} /></button></Tooltip>
    </div>
    {(conflict || invalid) && <p className="settings-error" role="alert"><Icon name="alert" size={12} />{t(conflict ? "next.settings.conflict" : "settings.e.required")}</p>}
    {commandFound === false && <p id={warningId} className="open-in-warning" role="status"><Icon name="alert" size={12} />{t("settings.e.commandNotFound", { app: APP_NAME })}</p>}
  </li>;
}

/** S-SE-10: the permission timeout, two confirmations, and the apps a worktree can be opened in. */
export function GeneralSection({ settings: s, save, errors, visible, next }: PreferenceProps) {
  const t = useT();
  const writeError = useSettingsWriteError();
  const [general, setGeneral] = useSettingsBlock("general");
  const [appearance, setAppearance] = useSettingsBlock("appearance");
  const [trayError, setTrayError] = useState<string | DescribedError>("");
  const [blockErrors, setBlockErrors] = useState<Record<string, string | DescribedError>>({});
  const [drafts, setDrafts] = useState<OpenIn[]>([]);
  const nextCustomId = useRef(general.open_in.reduce((next, app) => {
    const match = /^custom-(\d+)$/.exec(app.id);
    return match ? Math.max(next, Number(match[1]) + 1) : next;
  }, 1));
  const pending = useRef(Promise.resolve());
  const saveTray = (minimize_to_tray_on_close: boolean) => {
    pending.current = pending.current.then(async () => {
      try {
        await setAppearance({ ...(useSettings.getState().settings?.appearance ?? appearance), minimize_to_tray_on_close });
        setTrayError("");
      } catch (error) { setTrayError(writeError(error)); }
    });
  };
  const [minutes, setMinutes] = useState(String(s.permission_timeout_secs / 60));
  const timeout = useSettingDraft(String(s.permission_timeout_secs / 60));
  const [invalid, setInvalid] = useState(false);
  function saveMinutes(text: string) {
    const n = Number(text);
    const valid = Number.isInteger(n) && n >= 1 && n <= 120;
    setInvalid(!valid);
    if (!valid) return;
    const write = () => save("general.timeout", { permission_timeout_secs: n * 60 });
    if (next) void timeout.commit(String(n), write);
    else void write();
  }
  useEffect(() => setMinutes(String(s.permission_timeout_secs / 60)), [s.permission_timeout_secs]);
  const write = (id: string, update: (current: GeneralSettings) => GeneralSettings, onSaved?: () => void) => {
    const result = pending.current.then(async () => {
      setBlockErrors(old => ({ ...old, [id]: "" }));
      try {
        await setGeneral(update(useSettings.getState().settings?.general ?? SETTINGS_BLOCK_DEFAULTS.general));
        onSaved?.();
        return true;
      } catch (e) {
        setBlockErrors(old => ({ ...old, [id]: writeError(e) }));
        return false;
      }
    });
    pending.current = result.then(() => undefined);
    return result;
  };
  const apps = [...general.open_in, ...drafts.filter(d => !general.open_in.some(a => a.id === d.id))];
  const full = apps.length >= MAX_APPS;
  const setApps = (update: (current: OpenIn[]) => OpenIn[], onSaved?: () => void) => {
    return write("general.open_in", current => {
      const open_in = update(current.open_in);
      return { ...current, open_in, open_in_default: open_in.some(a => a.id === current.open_in_default) ? current.open_in_default : null };
    }, onSaved);
  };
  const customId = () => {
    for (const app of apps) {
      const match = /^custom-(\d+)$/.exec(app.id);
      if (match) nextCustomId.current = Math.max(nextCustomId.current, Number(match[1]) + 1);
    }
    while (apps.some(a => a.id === `custom-${nextCustomId.current}`)) nextCustomId.current++;
    return `custom-${nextCustomId.current++}`;
  };
  return <>
    <SettingsGroup>
      {visible("general.language") && <SettingsRow id="general.language" label={t("settings.language")} description={t("settings.languageDescription")} error={errors["general.language"]}>
        <select id="general.language" className="select" value={s.language} onChange={e => void save("general.language", { language: e.target.value as Language })}>
          <option value="system">{t("settings.language.system")}</option>
          <option value="en">{t("settings.language.en")}</option><option value="vi">{t("settings.language.vi")}</option>
        </select>
      </SettingsRow>}
      {visible("general.timeout") && <SettingsRow id="general.timeout" label={t("settings.timeout")} description={t("settings.e.timeoutDescription")} error={next && timeout.conflict ? t("next.settings.conflict") : invalid ? t("settings.timeout.range") : errors["general.timeout"]}>
        <input id="general.timeout" type="number" className="settings-number has-unit" min={1} max={120} step={1} value={next ? timeout.draft : minutes} data-local-escape={next && timeout.dirty ? "" : undefined} onChange={e => {
          if (next) { timeout.setDraft(e.target.value); setInvalid(false); }
          else { setMinutes(e.target.value); saveMinutes(e.target.value); }
        }} onBlur={() => { if (next && timeout.dirty) saveMinutes(timeout.draft); }} onKeyDown={event => {
          if (!next || composing(event)) return;
          if (event.key === "Enter") { event.preventDefault(); saveMinutes(timeout.draft); }
          if (event.key === "Escape" && timeout.dirty) { event.preventDefault(); timeout.reset(); setInvalid(false); }
        }} />
        <span className="settings-number-unit" aria-hidden="true">{t("settings.e.minutes")}</span>
      </SettingsRow>}
    </SettingsGroup>
    <SettingsGroup title={t("settings.e.confirmations")}>
      {visible("general.confirm_close_running") && <SettingsRow id="general.confirm_close_running" label={t("settings.e.closeRunning")} description={t("settings.e.closeRunningDescription")} error={blockErrors["general.confirm_close_running"]}>
        <Switch id="general.confirm_close_running" checked={general.confirm_close_running} onCheckedChange={v => write("general.confirm_close_running", current => ({ ...current, confirm_close_running: v }))} />
      </SettingsRow>}
      {visible("general.confirm_delete_worktree") && <SettingsRow id="general.confirm_delete_worktree" label={t("settings.e.deleteWorktree")} description={t("settings.e.deleteWorktreeDescription")} error={blockErrors["general.confirm_delete_worktree"]}>
        <Switch id="general.confirm_delete_worktree" checked={general.confirm_delete_worktree} onCheckedChange={v => write("general.confirm_delete_worktree", current => ({ ...current, confirm_delete_worktree: v }))} />
      </SettingsRow>}
    </SettingsGroup>
    {visible("general.open_in") && <SettingsGroup title={t("settings.e.openIn")}>
      <div className="settings-field open-in" data-settings-row data-row="general.open_in" data-settings-section="general.open_in" data-settings-search-title={t("settings.e.openIn")}>
        <div className="settings-label"><span>{t("settings.e.openInApps")}</span><p className="settings-description">{t("settings.e.openInDescription")}</p></div>
        {apps.length ? <ol className="open-in-list">{apps.map((app, i) => <AppRow key={app.id} app={app} index={i} last={i === general.open_in.length - 1} draft={!general.open_in.some(a => a.id === app.id)} next={next}
          onChange={next => {
            return setApps(current => current.some(a => a.id === app.id) ? current.map(a => a.id === app.id ? next : a) : [...current, next],
              () => setDrafts(rows => rows.filter(a => a.id !== app.id)));
          }} onRemove={() => {
            setDrafts(rows => rows.filter(a => a.id !== app.id));
            setApps(current => current.filter(a => a.id !== app.id));
          }} onMove={delta => {
            setApps(current => {
              const index = current.findIndex(a => a.id === app.id);
              if (index < 0 || index + delta < 0 || index + delta >= current.length) return current;
              const reordered = [...current];
              [reordered[index], reordered[index + delta]] = [reordered[index + delta]!, reordered[index]!];
              return reordered;
            });
          }} />)}</ol>
          : <p className="settings-description open-in-empty">{t("settings.e.noApps")}</p>}
        <div className="open-in-add">
          {PRESETS.map(p => {
            const added = apps.some(a => a.id === p.id);
            return <button key={p.id} type="button" className={next ? "btn btn-ghost btn-sm" : "btn btn-outline btn-sm"} disabled={added || full} aria-label={t("settings.e.addPreset", { app: p.label })} onClick={() => setApps(current => current.some(a => a.id === p.id) || current.length >= MAX_APPS ? current : [...current, p])}>
              <Icon name={added ? "check" : "plus"} size={12} />{p.label}
            </button>;
          })}
          <button type="button" className="btn btn-ghost btn-sm" disabled={full} onClick={() => setDrafts([...drafts, { id: customId(), label: "", program: "", args: ["{path}"] }])}><Icon name="plus" size={12} />{t("settings.e.addCustom")}</button>
        </div>
        {blockErrors["general.open_in"] && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={blockErrors["general.open_in"]} /></div>}
      </div>
    </SettingsGroup>}
    <SettingsGroup title={t("settings.u.window")}>
      {visible("appearance.tray") && <SettingsRow id="appearance.tray" label={t("settings.u.tray")} description={t("settings.u.trayDescription")} error={trayError}>
        <Switch id="appearance.tray" aria-label={t("settings.u.tray")} checked={appearance.minimize_to_tray_on_close} onCheckedChange={saveTray} />
      </SettingsRow>}
    </SettingsGroup>
  </>;
}

export const pane = {
  id: "general", group: "app", icon: "sliders", order: 0,
  titleKey: "settings.section.general", descKey: "settings.pane.general.description",
  entries: [
    { id: "general.language", titleKey: "settings.language", descKey: "settings.languageDescription", keywords: ["language", "ngôn ngữ", "English", "Tiếng Việt", "system", "hệ thống"] },
    { id: "general.timeout", titleKey: "settings.timeout", descKey: "settings.e.timeoutDescription", keywords: ["permission", "timeout", "cấp quyền", "thời gian chờ"] },
    { id: "general.confirm_close_running", titleKey: "settings.e.closeRunning", descKey: "settings.e.closeRunningDescription", keywords: ["confirm", "stop", "sleep", "terminal", "command", "xác nhận", "dừng", "cho ngủ", "lệnh"] },
    { id: "general.confirm_delete_worktree", titleKey: "settings.e.deleteWorktree", descKey: "settings.e.deleteWorktreeDescription", keywords: ["confirm", "delete", "xác nhận", "xoá"] },
    { id: "general.open_in", titleKey: "settings.e.openIn", descKey: "settings.e.openInDescription", keywords: ["open in", "editor", "vs code", "cursor", "zed", "mở trong", "trình soạn thảo"] },
    { id: "appearance.tray", titleKey: "settings.u.tray", descKey: "settings.u.trayDescription", keywords: ["tray", "khay", "close", "đóng", "minimize", "thu nhỏ", "background", "chạy nền"] },
  ],
  Component: GeneralSection,
} satisfies SettingsPane;
