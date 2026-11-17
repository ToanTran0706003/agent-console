import { useT } from "../../i18n";
import { SECTIONS, type SectionId } from "./rows";

export function SettingsNav({ section, onSelect }: { section: SectionId; onSelect: (section: SectionId) => void }) {
  const t = useT();
  return <nav className="settings-nav" aria-label={t("sidebar.settings")}>
    {SECTIONS.map(s => <button key={s.id} type="button" aria-current={section === s.id ? "page" : undefined} onClick={() => onSelect(s.id)}>{t(s.labelKey)}</button>)}
  </nav>;
}
