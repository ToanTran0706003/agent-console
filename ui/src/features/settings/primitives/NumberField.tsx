import { useEffect, useState } from "react";
import { useT } from "../../../i18n";
import { SettingsRow } from "./SettingsRow";

export function NumberField({ id, label, description, value, onChange, min = -Infinity, max = Infinity, integer, defaultValue, onClear, clearOnZero, suffix, disabled, error }: {
  id: string; label: string; description?: string; value: number | null; onChange: (value: number) => void;
  min?: number; max?: number; integer?: boolean; defaultValue?: number; onClear?: () => void; clearOnZero?: boolean; suffix?: string; disabled?: boolean; error?: string;
}) {
  const t = useT();
  const [draft, setDraft] = useState(String(value ?? ""));
  useEffect(() => setDraft(String(value ?? "")), [value]);
  const commit = () => {
    const n = Number(draft);
    if ((!draft.trim() || (clearOnZero && n === 0)) && onClear) { onClear(); setDraft(""); return; }
    if (!draft.trim() || !Number.isFinite(n) || (integer && !Number.isSafeInteger(n))) { setDraft(String(value ?? "")); return; }
    const next = Math.max(min, Math.min(max, n));
    setDraft(String(next));
    if (next !== value) onChange(next);
  };
  const detail = [description, defaultValue === undefined ? null : t("settings.field.default", { value: defaultValue })].filter(Boolean).join(" · ");
  return <SettingsRow id={id} label={label} description={detail || undefined} error={error}>
    <input id={id} type="number" className="input settings-number" value={draft} min={Number.isFinite(min) ? min : undefined} max={Number.isFinite(max) ? max : undefined} step={integer ? 1 : "any"} disabled={disabled} onChange={e => setDraft(e.target.value)} onBlur={commit} onKeyDown={e => { if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); commit(); } }} />
    {suffix && <span className="settings-description">{suffix}</span>}
  </SettingsRow>;
}
