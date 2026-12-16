import { useState } from "react";
import type { PermissionMode } from "../../../../bindings/PermissionMode";
import type { SettingsPatch } from "../../../../bindings/SettingsPatch";
import { useT } from "../../../../i18n";
import { modesOf } from "../../../../features/chat/ModeChip";
import { Icon } from "../../../../ui/Icon";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { PreferenceProps } from "../../../../features/settings/controls";

/**
 * The mode the new sessions of an agent start in (S-PM-3). Bypass is confirmed in the page before it is saved (S-PM-2):
 * choosing it only shows the question, so a slip of the mouse never turns the checks off.
 */
export function StartModeField({ agent, settings: s, save, errors }: Pick<PreferenceProps, "settings" | "save" | "errors"> & { agent: "claude" | "codex" }) {
  const t = useT();
  const [asking, setAsking] = useState(false);
  const id = `agents.${agent}.mode`;
  const name = t(`agent.${agent}`);
  const patch = (mode: PermissionMode): SettingsPatch => (agent === "claude" ? { claude_defaults: { permission_mode: mode } } : { codex_defaults: { permission_mode: mode } });
  const current = s[`${agent}_defaults`].permission_mode;
  return (
    <SettingsRow id={id} label={t("settings.look15.mode")} description={t("settings.look15.modeDescription")} error={errors[id]}>
      <select
        className="select"
        id={id}
        aria-label={t(agent === "claude" ? "settings.startMode.claude" : "settings.startMode.codex")}
        value={current}
        onChange={e => {
          const mode = e.target.value as PermissionMode;
          setAsking(mode === "bypass");
          if (mode !== "bypass") void save(id, patch(mode));
        }}
      >
        {modesOf(agent).map(mode => (
          <option key={mode} value={mode}>
            {t(`mode.${mode}`)}
          </option>
        ))}
      </select>
      {asking ? (
        <div className="settings-confirm" role="alert">
          <span><Icon name="alert" size={12} />{t("settings.startMode.bypassConfirm", { agent: name })}</span>
          <button
            type="button"
            className="btn btn-destructive btn-sm"
            onClick={() => {
              setAsking(false);
              void save(id, patch("bypass"));
            }}
          >
            <Icon name="alert" />{t("settings.startMode.confirm")}
          </button>
          <button type="button" className="btn btn-outline btn-sm" onClick={() => setAsking(false)}>
            {t("settings.startMode.cancel")}
          </button>
        </div>
      ) : null}
    </SettingsRow>
  );
}
