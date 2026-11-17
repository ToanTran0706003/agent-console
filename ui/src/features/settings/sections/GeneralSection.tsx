import { useEffect, useState } from "react";
import type { Language } from "../../../bindings/Language";
import type { Theme } from "../../../bindings/Theme";
import type { KeepAwake } from "../../../bindings/KeepAwake";
import { useT } from "../../../i18n";
import { UI_SCALES } from "../../../state/settings";
import { Field } from "../Field";
import type { PreferenceProps } from "../controls";

export function GeneralSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  const [minutes, setMinutes] = useState(String(s.permission_timeout_secs / 60));
  const [invalid, setInvalid] = useState(false);
  useEffect(() => setMinutes(String(s.permission_timeout_secs / 60)), [s.permission_timeout_secs]);
  return <>
    {visible("general.scale") && <Field id="general.scale" label={t("settings.uiScale")} error={errors["general.scale"]}>
      <select id="general.scale" value={s.ui_scale} onChange={e => void save("general.scale", { ui_scale: Number(e.target.value) })}>
        {UI_SCALES.map(value => <option key={value} value={value}>{value}%</option>)}
      </select>
    </Field>}
    {visible("general.language") && <Field id="general.language" label={t("settings.language")} error={errors["general.language"]}>
      <select id="general.language" value={s.language} onChange={e => void save("general.language", { language: e.target.value as Language })}><option value="vi">{t("settings.language.vi")}</option><option value="en">{t("settings.language.en")}</option></select>
    </Field>}
    {visible("general.theme") && <Field id="general.theme" label={t("settings.theme")} error={errors["general.theme"]}>
      <select id="general.theme" value={s.theme} onChange={e => void save("general.theme", { theme: e.target.value as Theme })}>{(["system", "light", "dark"] as const).map(v => <option key={v} value={v}>{t(`theme.${v}`)}</option>)}</select>
    </Field>}
    {visible("general.awake") && <Field id="general.awake" label={t("settings.awake")} error={errors["general.awake"]}>
      <select id="general.awake" value={s.keep_awake} onChange={e => void save("general.awake", { keep_awake: e.target.value as KeepAwake })}>{(["auto", "on", "off"] as const).map(v => <option key={v} value={v}>{t(`settings.awake.${v}`)}</option>)}</select>
    </Field>}
    {visible("general.timeout") && <Field id="general.timeout" label={t("settings.timeout")} error={invalid ? t("settings.timeout.range") : errors["general.timeout"]}>
      <input id="general.timeout" type="number" min={1} max={120} step={1} value={minutes} onChange={e => {
        setMinutes(e.target.value);
        const n = Number(e.target.value);
        const valid = Number.isInteger(n) && n >= 1 && n <= 120;
        setInvalid(!valid);
        if (valid) void save("general.timeout", { permission_timeout_secs: n * 60 });
      }} />
    </Field>}
  </>;
}
