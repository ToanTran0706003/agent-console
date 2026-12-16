import { useContext, useState } from "react";
import type { Api } from "../../../../ipc/api";
import type { WorktreeSettings } from "../../../../bindings/WorktreeSettings";
import { useT } from "../../../../i18n";
import { SettingsWriteMode, useSettingsWriteError } from "../../saveSettings";
import { useSettingDraft } from "../../useSettingDraft";
import { useApi } from "../../../../ipc/context";
import type { DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { composing } from "../../../../ui/hotkeys";

// Contributions mount separately, but edits to a replaced block must share one queue per API.
const queues = new WeakMap<Api, Promise<unknown>>();
export function useWorktreeEditor() {
  const api = useApi();
  const writeError = useSettingsWriteError();
  const [value, replace] = useSettingsBlock("worktree");
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const save = (id: string, patch: Partial<WorktreeSettings> | ((latest: WorktreeSettings) => Partial<WorktreeSettings>)) => {
    const result = (queues.get(api) ?? Promise.resolve()).then(async () => {
      try {
        const latest = useSettings.getState().settings?.worktree ?? value;
        await replace({ ...latest, ...(typeof patch === "function" ? patch(latest) : patch) });
        setErrors(old => ({ ...old, [id]: "" }));
        return true;
      } catch (error) { setErrors(old => ({ ...old, [id]: writeError(error) })); return false; }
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
  const t = useT();
  const nextUi = useContext(SettingsWriteMode);
  const { draft, setDraft, conflict, dirty, reset } = useSettingDraft(value, nextUi);
  const [busy, setBusy] = useState(false);
  const commit = async () => {
    if (busy || conflict || !dirty) return;
    setBusy(true);
    try { if (!await save(draft) && !nextUi) reset(); } finally { setBusy(false); }
  };
  const edit = (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setDraft(e.target.value);
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (composing(e)) return;
    if (e.key === "Escape" && nextUi && dirty) reset();
    if (e.key === "Enter" && !(multiline && e.shiftKey)) { e.preventDefault(); void commit(); }
  };
  const escapesLocally = nextUi && dirty ? "" : undefined;
  return <SettingsRow id={id} label={label} description={description} error={conflict ? t("next.settings.conflict") : error}>
    {multiline
      ? <textarea className="textarea g2-script" rows={4} id={id} aria-label={label} value={draft} disabled={busy} placeholder={placeholder}
          data-local-escape={escapesLocally} onChange={edit} onBlur={() => void commit()} onKeyDown={onKeyDown} />
      : <input className="input" id={id} aria-label={label} value={draft} disabled={busy} placeholder={placeholder}
          data-local-escape={escapesLocally} onChange={edit} onBlur={() => void commit()} onKeyDown={onKeyDown} />}
  </SettingsRow>;
}
