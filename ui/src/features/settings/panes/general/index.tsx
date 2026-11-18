import { useEffect, useState } from "react";
import type { GeneralSettings } from "../../../../bindings/GeneralSettings";
import type { OpenIn } from "../../../../bindings/OpenIn";
import { useT } from "../../../../i18n";
import { errorText } from "../../../../ipc/errorText";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import type { PreferenceProps } from "../../controls";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import type { SettingsPane } from "../../registry";
import { useSettingsBlock } from "../../useSettingsBlock";
import "./general.css";

const MAX_APPS = 8;
/** Editors most people here have; any other app is a custom row. */
const PRESETS: OpenIn[] = [
  { id: "vscode", label: "VS Code", program: "code", args: ["{path}"] },
  { id: "cursor", label: "Cursor", program: "cursor", args: ["{path}"] },
  { id: "zed", label: "Zed", program: "zed", args: ["{path}"] },
];

/** One app: name and command commit on blur, so a half-typed command is never saved. */
function AppRow({ app, index, onChange, onRemove }: { app: OpenIn; index: number; onChange(next: OpenIn): void; onRemove(): void }) {
  const t = useT();
  const [label, setLabel] = useState(app.label), [program, setProgram] = useState(app.program);
  useEffect(() => { setLabel(app.label); setProgram(app.program); }, [app.label, app.program]);
  const commit = () => { if (label !== app.label || program !== app.program) onChange({ ...app, label: label.trim(), program: program.trim() }); };
  const name = app.label || t("settings.e.newApp");
  return <li className="open-in-app">
    <input className="input" aria-label={t("settings.e.appName", { n: index + 1 })} placeholder={t("settings.e.appNamePlaceholder")} value={label} onChange={e => setLabel(e.target.value)} onBlur={commit} />
    <input className="input open-in-program" aria-label={t("settings.e.appCommand", { n: index + 1 })} placeholder={t("settings.e.commandPlaceholder")} spellCheck={false} value={program} onChange={e => setProgram(e.target.value)} onBlur={commit} />
    <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("settings.e.remove", { app: name })} title={t("settings.e.remove", { app: name })} onClick={onRemove}><Icon name="trash" size={14} /></button>
  </li>;
}

/** S-SE-10: the permission timeout, two confirmations, and the apps a worktree can be opened in. */
export function GeneralSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  const [general, setGeneral] = useSettingsBlock("general");
  const [blockError, setBlockError] = useState("");
  const [minutes, setMinutes] = useState(String(s.permission_timeout_secs / 60));
  const [invalid, setInvalid] = useState(false);
  useEffect(() => setMinutes(String(s.permission_timeout_secs / 60)), [s.permission_timeout_secs]);
  const write = (next: GeneralSettings) => { setBlockError(""); setGeneral(next).catch(e => setBlockError(errorText(e))); };
  const apps = general.open_in;
  const full = apps.length >= MAX_APPS;
  const setApps = (open_in: OpenIn[]) => write({ ...general, open_in, open_in_default: open_in.some(a => a.id === general.open_in_default) ? general.open_in_default : null });
  const customId = () => { let n = 1; while (apps.some(a => a.id === `custom-${n}`)) n++; return `custom-${n}`; };
  return <>
    <SettingsGroup>
      {visible("general.timeout") && <SettingsRow id="general.timeout" label={t("settings.timeout")} description={t("settings.e.timeoutDescription")} error={invalid ? t("settings.timeout.range") : errors["general.timeout"]}>
        <input id="general.timeout" type="number" className="settings-number has-unit" min={1} max={120} step={1} value={minutes} onChange={e => {
          setMinutes(e.target.value);
          const n = Number(e.target.value);
          const valid = Number.isInteger(n) && n >= 1 && n <= 120;
          setInvalid(!valid);
          if (valid) void save("general.timeout", { permission_timeout_secs: n * 60 });
        }} />
        <span className="settings-number-unit" aria-hidden="true">{t("settings.e.minutes")}</span>
      </SettingsRow>}
    </SettingsGroup>
    <SettingsGroup title={t("settings.e.confirmations")}>
      {visible("general.confirm_close_running") && <SettingsRow id="general.confirm_close_running" label={t("settings.e.closeRunning")} description={t("settings.e.closeRunningDescription")}>
        <Switch id="general.confirm_close_running" checked={general.confirm_close_running} onCheckedChange={v => write({ ...general, confirm_close_running: v })} />
      </SettingsRow>}
      {visible("general.confirm_delete_worktree") && <SettingsRow id="general.confirm_delete_worktree" label={t("settings.e.deleteWorktree")} description={t("settings.e.deleteWorktreeDescription")}>
        <Switch id="general.confirm_delete_worktree" checked={general.confirm_delete_worktree} onCheckedChange={v => write({ ...general, confirm_delete_worktree: v })} />
      </SettingsRow>}
    </SettingsGroup>
    {visible("general.open_in") && <SettingsGroup title={t("settings.e.openIn")}>
      <div className="settings-field open-in" data-settings-row data-row="general.open_in" data-settings-section="general.open_in" data-settings-search-title={t("settings.e.openIn")}>
        <div className="settings-label"><span>{t("settings.e.openInApps")}</span><p className="settings-description">{t("settings.e.openInDescription")}</p></div>
        {apps.length ? <ol className="open-in-list">{apps.map((app, i) => <AppRow key={app.id} app={app} index={i}
          onChange={next => setApps(apps.map(a => a.id === app.id ? next : a))} onRemove={() => setApps(apps.filter(a => a.id !== app.id))} />)}</ol>
          : <p className="settings-description open-in-empty">{t("settings.e.noApps")}</p>}
        <div className="open-in-add">
          {PRESETS.map(p => {
            const added = apps.some(a => a.id === p.id);
            return <button key={p.id} type="button" className="btn btn-outline btn-sm" disabled={added || full} aria-label={t("settings.e.addPreset", { app: p.label })} onClick={() => setApps([...apps, p])}>
              <Icon name={added ? "check" : "plus"} size={12} />{p.label}
            </button>;
          })}
          <button type="button" className="btn btn-ghost btn-sm" disabled={full} onClick={() => setApps([...apps, { id: customId(), label: "", program: "", args: ["{path}"] }])}><Icon name="plus" size={12} />{t("settings.e.addCustom")}</button>
        </div>
        {blockError && <p className="settings-error" role="alert"><Icon name="alert" size={12} />{blockError}</p>}
      </div>
    </SettingsGroup>}
  </>;
}

export const pane = {
  id: "general", group: "setup", icon: "sliders", order: 0,
  titleKey: "settings.section.general", descKey: "settings.pane.general.description",
  entries: [
    { id: "general.timeout", titleKey: "settings.timeout", descKey: "settings.e.timeoutDescription", keywords: ["permission", "timeout", "cấp quyền", "thời gian chờ"] },
    { id: "general.confirm_close_running", titleKey: "settings.e.closeRunning", descKey: "settings.e.closeRunningDescription", keywords: ["confirm", "stop", "sleep", "xác nhận", "dừng", "cho ngủ"] },
    { id: "general.confirm_delete_worktree", titleKey: "settings.e.deleteWorktree", descKey: "settings.e.deleteWorktreeDescription", keywords: ["confirm", "delete", "xác nhận", "xoá"] },
    { id: "general.open_in", titleKey: "settings.e.openIn", descKey: "settings.e.openInDescription", keywords: ["open in", "editor", "vs code", "cursor", "zed", "mở trong", "trình soạn thảo"] },
  ],
  Component: GeneralSection,
} satisfies SettingsPane;
