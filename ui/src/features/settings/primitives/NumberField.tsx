import type { DescribedError } from "../../../ipc/errorText";
import { useEffect, useState } from "react";
import { useT } from "../../../i18n";
import { SettingsRow } from "./SettingsRow";
import { composing } from "../../../ui/hotkeys";

export function NumberField({ id, label, description, value, onChange, min = -Infinity, max = Infinity, integer, defaultValue, onClear, clearOnZero, suffix, disabled, error }: {
  id: string; label: string; description?: string; value: number | null; onChange: (value: number) => void;
  min?: number; max?: number; integer?: boolean; defaultValue?: number; onClear?: () => void; clearOnZero?: boolean; suffix?: string; disabled?: boolean; error?: string | DescribedError;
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
  const input = <input id={id} type="number" className={`input settings-number${suffix ? " has-unit" : ""}`} value={draft} min={Number.isFinite(min) ? min : undefined} max={Number.isFinite(max) ? max : undefined} step={integer ? 1 : "any"} disabled={disabled} onChange={e => setDraft(e.target.value)} onBlur={commit} onKeyDown={e => { if (e.key === "Enter" && !composing(e)) { e.preventDefault(); commit(); } }} />;
  return <SettingsRow id={id} label={label} description={detail || undefined} error={error}>
    {input}
    {suffix && <span className="settings-number-unit" aria-hidden="true">{suffix}</span>}
  </SettingsRow>;
}
