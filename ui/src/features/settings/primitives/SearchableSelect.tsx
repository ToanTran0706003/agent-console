import { useState } from "react";
import { useT } from "../../../i18n";
import { fold } from "../filter";

/** Keep native keyboard navigation and user.selectOptions support. */
export function SearchableSelect({ id, label, value, options, onChange, disabled }: { id?: string; label: string; value: string; options: readonly { value: string; label: string; detail?: string; group?: string }[]; onChange: (value: string) => void; disabled?: boolean }) {
  const t = useT();
  const [query, setQuery] = useState("");
  const matches = options.filter(option => option.value === value || fold(`${option.label} ${option.detail ?? ""}`).includes(fold(query)));
  const groups = [...new Set(matches.map(option => option.group))];
  return <div className="settings-searchable-select"><input className="input" aria-label={t("settings.field.searchOptions", { label })} value={query} onChange={e => setQuery(e.target.value)} disabled={disabled} />
    <span className="select-wrap"><select className="select" id={id} aria-label={label} value={value} disabled={disabled} onChange={e => onChange(e.target.value)}>
      {groups.map(group => group ? <optgroup key={group} label={group}>{matches.filter(o => o.group === group).map(o => <option key={o.value} value={o.value}>{o.label}{o.detail ? ` · ${o.detail}` : ""}</option>)}</optgroup> : matches.filter(o => !o.group).map(o => <option key={o.value} value={o.value}>{o.label}{o.detail ? ` · ${o.detail}` : ""}</option>))}
    </select></span>
  </div>;
}
