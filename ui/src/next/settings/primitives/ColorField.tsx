import { useEffect, useState } from "react";
import { SettingsRow } from "./SettingsRow";
import { composing } from "../../../ui/hotkeys";

const normalize = (value: string, fallback: string) => /^#[0-9a-f]{6}$/i.test(value) ? value.toLowerCase() : /^#[0-9a-f]{3}$/i.test(value) ? `#${value.slice(1).split("").map(c => c + c).join("")}`.toLowerCase() : fallback;

export function ColorField({ id, label, description, value, fallback, onChange }: { id: string; label: string; description?: string; value: string; fallback: string; onChange: (value: string) => void }) {
  const normalized = normalize(value, fallback);
  const [draft, setDraft] = useState(normalized);
  useEffect(() => setDraft(normalized), [normalized]);
  const commit = () => { const next = normalize(draft, normalized); setDraft(next); if (next !== normalized) onChange(next); };
  return <SettingsRow id={id} label={label} description={description}>
    <input type="color" className="input settings-color" aria-label={label} value={normalized} onChange={e => { setDraft(e.target.value); onChange(e.target.value); }} />
    <input className="input settings-color-hex" id={id} value={draft} onChange={e => setDraft(e.target.value)} onBlur={commit} onKeyDown={e => { if (e.key === "Enter" && !composing(e)) { e.preventDefault(); commit(); } }} />
  </SettingsRow>;
}
