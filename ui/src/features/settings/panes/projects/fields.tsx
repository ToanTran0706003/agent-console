import { useEffect, useState } from "react";
import type { Api } from "../../../../ipc/api";
import type { WorktreeSettings } from "../../../../bindings/WorktreeSettings";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { useSettingsBlock } from "../../useSettingsBlock";
import { SettingsRow } from "../../primitives/SettingsRow";
import { composing } from "../../../../ui/hotkeys";

// Contributions mount separately, but edits to a replaced block must share one queue per API.
const queues = new WeakMap<Api, Promise<unknown>>();
export function useWorktreeEditor() {
  const api = useApi();
  const [value, replace] = useSettingsBlock("worktree");
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const save = (id: string, patch: Partial<WorktreeSettings> | ((latest: WorktreeSettings) => Partial<WorktreeSettings>)) => {
    const result = (queues.get(api) ?? Promise.resolve()).then(async () => {
      try {
        const latest = useSettings.getState().settings?.worktree ?? value;
        await replace({ ...latest, ...(typeof patch === "function" ? patch(latest) : patch) });
        setErrors(old => ({ ...old, [id]: "" }));
        return true;
      } catch (error) { setErrors(old => ({ ...old, [id]: describeError(error) })); return false; }
    });
    queues.set(api, result);
    return result;
  };
  return { value, save, errors };
}

/** A draft commits on blur or Enter, never on each script keystroke. */
export function DraftRow({ id, label, description, error, value, save, multiline, placeholder }: {
  id: string; label: string; description: string; error?: string | DescribedError; value: string; save(value: string): Promise<boolean>;
  multiline?: boolean; placeholder?: string;
}) {
  const [draft, setDraft] = useState(value);
  const [busy, setBusy] = useState(false);
  useEffect(() => setDraft(value), [value]);
  const commit = async () => {
    if (busy || draft === value) return;
    setBusy(true);
    try { if (!await save(draft)) setDraft(value); } finally { setBusy(false); }
  };
  const props = { id, "aria-label": label, value: draft, disabled: busy, placeholder,
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setDraft(e.target.value),
    onBlur: () => void commit(), onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === "Enter" && !composing(e) && !(multiline && e.shiftKey)) { e.preventDefault(); void commit(); }
    } };
  return <SettingsRow id={id} label={label} description={description} error={error}>
    {multiline ? <textarea className="textarea g2-script" rows={4} {...props} /> : <input className="input" {...props} />}
  </SettingsRow>;
}
