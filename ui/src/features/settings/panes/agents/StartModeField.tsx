import { useState } from "react";
import type { PermissionMode } from "../../../../bindings/PermissionMode";
import type { SettingsPatch } from "../../../../bindings/SettingsPatch";
import { useT } from "../../../../i18n";
import { modesOf } from "../../../chat/ModeChip";
import { Field } from "../../Field";
import type { PreferenceProps } from "../../controls";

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
    <Field id={id} label={t(agent === "claude" ? "settings.startMode.claude" : "settings.startMode.codex")} error={errors[id]}>
      <select
        id={id}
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
          <span>{t("settings.startMode.bypassConfirm", { agent: name })}</span>
          <button
            type="button"
            className="btn btn-destructive"
            onClick={() => {
              setAsking(false);
              void save(id, patch("bypass"));
            }}
          >
            {t("settings.startMode.confirm")}
          </button>
          <button type="button" className="btn btn-outline" onClick={() => setAsking(false)}>
            {t("settings.startMode.cancel")}
          </button>
        </div>
      ) : null}
    </Field>
  );
}
