import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import { useT } from "../../../../i18n";
import { Field } from "../../Field";
import type { PreferenceProps } from "../../controls";

export function GeneralSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  const [minutes, setMinutes] = useState(String(s.permission_timeout_secs / 60));
  const [invalid, setInvalid] = useState(false);
  useEffect(() => setMinutes(String(s.permission_timeout_secs / 60)), [s.permission_timeout_secs]);
  return <>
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

export const pane = {
  id: "general", group: "setup", icon: "sliders", order: 0,
  titleKey: "settings.section.general", descKey: "settings.pane.general.description",
  entries: [
    { id: "general.timeout", titleKey: "settings.timeout" },
  ],
  Component: props => <SettingsGroup><GeneralSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
