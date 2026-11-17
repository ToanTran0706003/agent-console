import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useT } from "../../../../i18n";
import type { SectionProps } from "../../controls";
import { SHORTCUTS } from "../../shortcuts";

export function ShortcutsSection({ visible }: SectionProps) {
  const t = useT();
  return <table className="settings-shortcuts"><tbody>{SHORTCUTS.map((s, i) => visible(`shortcut.${i}`) && <tr key={s.combo} data-row={`shortcut.${i}`} data-settings-section={`shortcut.${i}`} data-settings-search-title={t(s.labelKey)}><th scope="row">{t(s.labelKey)}</th><td><kbd className="kbd">{s.combo}</kbd></td></tr>)}</tbody></table>;
}

export const pane = {
  id: "shortcuts", group: "interface", icon: "keyboard", order: 4,
  titleKey: "settings.section.shortcuts", descKey: "settings.pane.shortcuts.description",
  entries: [
    ...SHORTCUTS.map((s, i) => ({ id: `shortcut.${i}`, titleKey: s.labelKey, keywords: [s.combo] })),
  ],
  Component: props => <SettingsGroup><ShortcutsSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
