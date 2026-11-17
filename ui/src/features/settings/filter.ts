import type { Key } from "../../i18n";
import { fold } from "../palette/search";
import type { SettingRow } from "./rows";

export function filterSettings(query: string, rows: SettingRow[], tr: (k: Key) => string): SettingRow[] {
  return rows.filter(row => fold(`${tr(row.labelKey)} ${(row.keywords ?? []).join(" ")}`).includes(fold(query)));
}
