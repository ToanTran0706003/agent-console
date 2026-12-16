import type { DescribedError } from "../../ipc/errorText";
import { useContext, useEffect, useState } from "react";
import type { Settings } from "../../bindings/Settings";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import type { BranchPrefix } from "../../bindings/BranchPrefix";
import type { Key } from "../../i18n";
import { useT } from "../../i18n";
import { SettingsWriteMode } from "../../next/settings/saveSettings";
import { useSettingDraft } from "../../next/settings/useSettingDraft";
import { Field } from "./Field";
import { composing } from "../../ui/hotkeys";

export type SectionProps = { next?: boolean; visible: (id: string) => boolean; projectId?: string };
export type PreferenceProps = SectionProps & {
  settings: Settings;
  errors: Record<string, string | DescribedError>;
  save: (id: string, patch: SettingsPatch) => Promise<boolean>;
};

export function TextControl({ id, value, save, multiline, placeholder, label, className = "" }: { id: string; value: string; save: (text: string) => Promise<boolean>; multiline?: boolean; placeholder?: string; label?: string; className?: string }) {
  const next = useContext(SettingsWriteMode);
  const t = useT();
  const { draft, setDraft, commit, reset, conflict, dirty } = useSettingDraft(value, next);
  const submit = () => void commit(draft, () => save(draft));
  const edit = (event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setDraft(event.target.value);
  const key = (event: React.KeyboardEvent) => {
    if (composing(event)) return;
    if (event.key === "Escape" && next && dirty) { event.preventDefault(); reset(); }
    if (event.key === "Enter" && (!multiline || !event.shiftKey)) { event.preventDefault(); submit(); }
  };
  return <>
    {multiline ? <textarea id={id} className={`textarea ${className}`.trim()} rows={8} value={draft} placeholder={placeholder} aria-label={label}
      aria-invalid={conflict} data-local-escape={next && dirty ? "" : undefined} onChange={edit} onBlur={submit} onKeyDown={key} />
      : <input id={id} className={`input ${className}`.trim()} value={draft} placeholder={placeholder} aria-label={label}
        aria-invalid={conflict} data-local-escape={next && dirty ? "" : undefined} onChange={edit} onBlur={submit} onKeyDown={key} />}
    {conflict && <p className="settings-error" role="alert">{t("next.settings.conflict")}</p>}
  </>;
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
