import type { DescribedError } from "../../ipc/errorText";
import { useEffect, useRef, useState } from "react";
import type { Settings } from "../../bindings/Settings";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import type { BranchPrefix } from "../../bindings/BranchPrefix";
import type { Key } from "../../i18n";
import { useT } from "../../i18n";
import { Field } from "./Field";
import { composing } from "../../ui/hotkeys";

export type SectionProps = { visible: (id: string) => boolean; projectId?: string };
export type PreferenceProps = SectionProps & {
  next?: boolean;
  settings: Settings;
  errors: Record<string, string | DescribedError>;
  save: (id: string, patch: SettingsPatch) => Promise<boolean>;
};

export function TextControl({ id, value, save, multiline, placeholder, label, className = "" }: { id: string; value: string; save: (text: string) => Promise<boolean>; multiline?: boolean; placeholder?: string; label?: string; className?: string }) {
  const [text, setText] = useState(value);
  const saved = useRef(value);
  const pending = useRef(false);
  useEffect(() => { setText(value); saved.current = value; }, [value]);
  const commit = async () => {
    if (pending.current || saved.current === text) return;
    pending.current = true;
    try { if (await save(text)) saved.current = text; }
    finally { pending.current = false; }
  };
  const props = { id, value: text, placeholder, "aria-label": label, onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setText(e.target.value), onBlur: () => void commit(), onKeyDown: (e: React.KeyboardEvent) => { if (e.key === "Enter" && !composing(e) && (!multiline || !e.shiftKey)) { e.preventDefault(); void commit(); } } };
  return multiline ? <textarea className={`textarea ${className}`.trim()} {...props} rows={8} /> : <input className={`input ${className}`.trim()} {...props} />;
}

export function PrefixControl({ id, labelKey, value, save, error }: { id: string; labelKey: Key; value: BranchPrefix; save: (prefix: BranchPrefix) => Promise<boolean>; error?: string | DescribedError }) {
  const t = useT();
  const [custom, setCustom] = useState(typeof value === "object");
  const [text, setText] = useState(typeof value === "object" ? value.custom : "");
  const [invalid, setInvalid] = useState(false);
  useEffect(() => { setCustom(typeof value === "object"); setText(typeof value === "object" ? value.custom : ""); setInvalid(false); }, [value]);
  const commit = () => {
    if (!text.trim()) { setInvalid(true); return; }
    setInvalid(false);
    if (typeof value !== "object" || value.custom !== text.trim()) void save({ custom: text.trim() });
  };
  return <Field id={id} label={t(labelKey)} error={invalid ? t("settings.prefix.required") : error}>
    <select id={id} value={custom ? "custom" : typeof value === "string" ? value : "custom"} onChange={e => {
      const next = e.target.value;
      setCustom(next === "custom"); setInvalid(false);
      if (next !== "custom") void save(next as "none" | "git_username");
    }}>
      <option value="none">{t("settings.prefix.none")}</option>
      <option value="git_username">{t("settings.prefix.username")}</option>
      <option value="custom">{t("settings.prefix.custom")}</option>
    </select>
    {custom && <><label htmlFor={`${id}-custom`}>{t("settings.prefix.text")}</label><input className="input" id={`${id}-custom`} value={text} onChange={e => setText(e.target.value)} onBlur={commit} onKeyDown={e => { if (e.key === "Enter" && !composing(e)) { e.preventDefault(); commit(); } }} /></>}
  </Field>;
}
