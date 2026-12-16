import { useContext, useRef, useState } from "react";
import type { Settings } from "../../../../bindings/Settings";
import type { DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { SettingsWriteMode, useSettingsWriteError } from "../../saveSettings";
import { useSettingDraft } from "../../useSettingDraft";
import { useT } from "../../../../i18n";
import { composing } from "../../../../ui/hotkeys";

/** Inline number control for compound rows and decimal settings. */
export function NumberInput({ id, label, value, min, max, step, onChange, onClear }: {
  id: string; label: string; value: number | null; min: number; max: number; step: number | "any";
  onChange: (value: number) => void; onClear?: () => void;
}) {
  const t = useT();
  const nextUi = useContext(SettingsWriteMode);
  const { draft, setDraft, conflict, reset, dirty } = useSettingDraft(String(value ?? ""), nextUi);
  const commit = () => {
    if (conflict) return;
    if (!draft.trim() && onClear) { onClear(); return; }
    const n = Number(draft);
    if (!draft.trim() || !Number.isFinite(n) || (step === 1 && !Number.isSafeInteger(n))) { setDraft(String(value ?? "")); return; }
    const next = Math.max(min, Math.min(max, n));
    setDraft(String(next));
    if (next !== value) onChange(next);
  };
  return <><input id={id} aria-label={label} type="number" className="input settings-number" value={draft} min={min} max={max} step={step} aria-invalid={conflict} data-local-escape={nextUi && dirty ? "" : undefined}
    onChange={e => setDraft(e.target.value)} onBlur={commit} onKeyDown={e => {
      if (composing(e)) return;
      if (e.key === "Escape" && nextUi && dirty) reset();
      if (e.key === "Enter") { e.preventDefault(); commit(); }
    }} />{conflict && <p className="settings-error" role="alert">{t("next.settings.conflict")}</p>}</>;
}

/** Only the changed block is sent; read the latest snapshot so adjacent row commits retain one another. */
export function useBlockEditor<K extends "terminal" | "network" | "agents_launch">(key: K) {
  const [value, replace] = useSettingsBlock(key);
  const writeError = useSettingsWriteError();
  const nextUi = useContext(SettingsWriteMode);
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const [revision, setRevision] = useState(0);
  const queue = useRef(Promise.resolve());
  const save = (id: string, patch: Partial<Settings[K]> | ((current: Settings[K]) => Partial<Settings[K]>)) => {
    const write = async () => {
      try {
        const latest = useSettings.getState().settings?.[key] ?? value;
        await replace({ ...latest, ...(typeof patch === "function" ? patch(latest) : patch) });
        setErrors(old => ({ ...old, [id]: "" }));
        return true;
      } catch (e) {
        setErrors(old => ({ ...old, [id]: writeError(e) }));
        if (!nextUi) setRevision(old => old + 1);
        return false;
      }
    };
    const result = queue.current.then(write);
    queue.current = result.then(() => {});
    return result;
  };
  return { value, save, errors, revision };
}

/** Commit on blur/Enter, retaining the draft after a refused save. Shift+Enter adds an env line. */
export function TextRow({ id, label, description, value, error, multiline = false, onCommit, disabled, className = "" }: {
  id: string; label: string; description?: string; value: string; error?: string | DescribedError; multiline?: boolean;
  onCommit: (text: string) => Promise<boolean>; disabled?: boolean; className?: string;
}) {
  const t = useT();
  const nextUi = useContext(SettingsWriteMode);
  const { draft, setDraft, conflict, reset, dirty } = useSettingDraft(value, nextUi);
  const [pending, setPending] = useState(false);
  const commit = async () => {
    if (pending || conflict || draft === value) return;
    setPending(true);
    try { await onCommit(draft); }
    finally { setPending(false); }
  };
  const edit = (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setDraft(e.target.value);
  const blur = () => void commit();
  const key = (e: React.KeyboardEvent) => {
    if (composing(e)) return;
    if (e.key === "Escape" && nextUi && dirty) reset();
    if (e.key === "Enter" && !(multiline && e.shiftKey)) { e.preventDefault(); void commit(); }
  };
  return <SettingsRow id={id} label={label} description={description} error={conflict ? t("next.settings.conflict") : error}>
    {multiline ? <textarea className={`textarea ${className}`.trim()} rows={3} id={id} value={draft} disabled={disabled} readOnly={pending} aria-busy={pending} aria-label={label}
      data-local-escape={nextUi && dirty ? "" : undefined} onChange={edit} onBlur={blur} onKeyDown={key} /> : <input className={`input ${className}`.trim()} id={id} value={draft} disabled={disabled} readOnly={pending} aria-busy={pending} aria-label={label}
      data-local-escape={nextUi && dirty ? "" : undefined} onChange={edit} onBlur={blur} onKeyDown={key} />}
  </SettingsRow>;
}
