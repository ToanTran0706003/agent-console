import { useT } from "../../../i18n";
import type { SectionProps } from "../controls";
import { SHORTCUTS } from "../shortcuts";

export function ShortcutsSection({ visible }: SectionProps) {
  const t = useT();
  return <table className="settings-shortcuts"><tbody>{SHORTCUTS.map((s, i) => visible(`shortcut.${i}`) && <tr key={s.combo} data-row={`shortcut.${i}`}><th scope="row">{t(s.labelKey)}</th><td><kbd>{s.combo}</kbd></td></tr>)}</tbody></table>;
}
