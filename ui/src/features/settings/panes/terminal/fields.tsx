import { useEffect, useRef, useState } from "react";
import type { Settings } from "../../../../bindings/Settings";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { SettingsRow } from "../../primitives/SettingsRow";
import { useSettingsBlock } from "../../useSettingsBlock";
import { composing } from "../../../../ui/hotkeys";

/** Inline number control for compound rows and decimal settings. */
export function NumberInput({ id, label, value, min, max, step, onChange, onClear }: {
  id: string; label: string; value: number | null; min: number; max: number; step: number | "any";
  onChange: (value: number) => void; onClear?: () => void;
}) {
  const [draft, setDraft] = useState(String(value ?? ""));
  useEffect(() => setDraft(String(value ?? "")), [value]);
  const commit = () => {
    if (!draft.trim() && onClear) { onClear(); return; }
    const n = Number(draft);
    if (!draft.trim() || !Number.isFinite(n) || (step === 1 && !Number.isSafeInteger(n))) { setDraft(String(value ?? "")); return; }
    const next = Math.max(min, Math.min(max, n));
    setDraft(String(next));
    if (next !== value) onChange(next);
  };
  return <input id={id} aria-label={label} type="number" className="input settings-number" value={draft} min={min} max={max} step={step}
    onChange={e => setDraft(e.target.value)} onBlur={commit} onKeyDown={e => {
      if (e.key === "Enter" && !composing(e)) { e.preventDefault(); commit(); }
    }} />;
}

/** Only the changed block is sent; read the latest snapshot so adjacent row commits retain one another. */
export function useBlockEditor<K extends "terminal" | "network" | "agents_launch">(key: K) {
  const [value, replace] = useSettingsBlock(key);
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
        setErrors(old => ({ ...old, [id]: describeError(e) }));
        setRevision(old => old + 1);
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
  const [draft, setDraft] = useState(value);
  const [pending, setPending] = useState(false);
  useEffect(() => setDraft(value), [value]);
  const commit = async () => {
    if (pending || draft === value) return;
    setPending(true);
    try { await onCommit(draft); }
    finally { setPending(false); }
  };
  const props = { id, value: draft, disabled, readOnly: pending, "aria-busy": pending, "aria-label": label,
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setDraft(e.target.value),
    onBlur: () => void commit(), onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === "Enter" && !composing(e) && !(multiline && e.shiftKey)) { e.preventDefault(); void commit(); }
    } };
  return <SettingsRow id={id} label={label} description={description} error={error}>
    {multiline ? <textarea className={`textarea ${className}`.trim()} rows={3} {...props} /> : <input className={`input ${className}`.trim()} {...props} />}
  </SettingsRow>;
}
