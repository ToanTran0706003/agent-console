import type { Language } from "../../../../bindings/Language";
import type { Theme } from "../../../../bindings/Theme";
import { useT } from "../../../../i18n";
import { UI_SCALES } from "../../../../state/settings";
import { Field } from "../../Field";
import type { PreferenceProps } from "../../controls";
import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";

function AppearanceSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  return <SettingsGroup>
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
  </SettingsGroup>;
}

export const pane = {
  id: "appearance", group: "interface", icon: "sun", order: 0,
  titleKey: "settings.section.appearance", descKey: "settings.pane.appearance.description",
  entries: [
    { id: "general.scale", titleKey: "settings.uiScale", keywords: ["zoom", "scale", "font", "phông chữ"] },
    { id: "general.language", titleKey: "settings.language" },
    { id: "general.theme", titleKey: "settings.theme", keywords: ["appearance"] },
  ],
  Component: AppearanceSection,
} satisfies SettingsPane;
