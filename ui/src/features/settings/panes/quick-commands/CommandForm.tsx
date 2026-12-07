import { useRef, useState } from "react";
import type { QuickCommand } from "../../../../bindings/QuickCommand";
import type { QuickCommandScope } from "../../../../bindings/QuickCommandScope";
import { useT } from "../../../../i18n";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useProjects } from "../../../../state/projects";
import { ErrorMessage } from "../../../../ui/ErrorState";
import { composing } from "../../../../ui/hotkeys";
import { Icon } from "../../../../ui/Icon";
import { Modal } from "../../../../ui/Modal";
import { Switch } from "../../../../ui/Switch";
import { Segmented } from "../../primitives/Segmented";
import { SettingsRow } from "../../primitives/SettingsRow";
import "./quick-commands.css";

export const length = (value: string) => Array.from(value).length;
export const scopeValue = (scope: QuickCommandScope) => scope.type === "global" ? "" : scope.project_id;
const scopeFrom = (value: string): QuickCommandScope => value ? { type: "project", project_id: value } : { type: "global" };

/** A new, empty terminal command in `scope`, as the Add form starts it. */
export function newQuickCommand(scope: QuickCommandScope): QuickCommand {
  return { id: crypto.randomUUID(), label: "", action: "terminal_command", agent: "claude", command: "", prompt: "", append_enter: true, scope };
}

export function ScopeOptions() {
  const t = useT();
  const projects = useProjects(s => s.projects);
  return <><option value="">{t("settings.q.global")}</option>{projects.map(project => <option key={project.id} value={project.id}>{project.name}</option>)}</>;
}

/** "n / max characters": past the limit it also takes the error colour (the text and the message under the field say it too). */
function Counter({ count, max }: { count: number; max: number }) {
  const t = useT();
  return <span className={count > max ? "quick-counter quick-counter-over" : "quick-counter"}>{t("settings.q.counter", { count, max })}</span>;
}

/**
 * The Add / Edit form of a quick command (S-SE-11), in a dialog. Settings › Quick commands and the title bar's commands menu
 * (M22-T01m) open it; `onSave` writes the block, and the form closes once that succeeds.
 */
export function CommandForm({ initial, editing, onClose, onSave }: { initial: QuickCommand; editing: boolean; onClose: () => void; onSave: (command: QuickCommand) => Promise<void> }) {
  const t = useT();
  const [draft, setDraft] = useState(initial);
  const [error, setError] = useState<string | DescribedError>("");
  const [saving, setSaving] = useState(false);
  const pending = useRef(false);
  const projects = useProjects(s => s.projects);
  const terminal = draft.action === "terminal_command";
  const body = terminal ? draft.command : draft.prompt;
  const labelLength = length(draft.label), bodyLength = length(body), bodyMax = terminal ? 4000 : 6000;
  const labelError = labelLength > 80 ? t("settings.q.labelLimit") : !draft.label.trim() ? t("settings.q.required") : "";
  const bodyError = bodyLength > bodyMax ? t(terminal ? "settings.q.commandLimit" : "settings.q.promptLimit") : !body.trim() ? t("settings.q.required") : "";
  const validAgent = terminal || draft.agent === "claude" || draft.agent === "codex";
  const validScope = draft.scope.type === "global" || projects.some(p => p.id === scopeValue(draft.scope));
  const valid = !labelError && !bodyError && validAgent && validScope;
  const patch = (next: Partial<QuickCommand>) => setDraft(old => ({ ...old, ...next }));
  const close = () => { if (!pending.current) onClose(); };
  const save = async () => {
    if (!valid || pending.current) return;
    pending.current = true; setSaving(true); setError("");
    try {
      await onSave({ ...draft, label: draft.label.trim(), command: terminal ? draft.command.trimEnd() : "", prompt: terminal ? "" : draft.prompt.trimEnd() });
      onClose();
    } catch (e) { setError(describeError(e)); }
    finally { pending.current = false; setSaving(false); }
  };
  return <Modal size="form" title={t(editing ? "settings.q.editTitle" : "settings.q.addTitle")} description={t("settings.q.formDescription")} onClose={close} footer={<>
    <button type="button" className="btn btn-outline" disabled={saving} onClick={close}>{t("common.cancel")}</button>
    <button type="submit" form="quick-command-form" className="btn btn-default" disabled={!valid || saving} aria-busy={saving}>{t("settings.q.save")}</button>
  </>}>
    <form id="quick-command-form" className="quick-form" onSubmit={e => { e.preventDefault(); void save(); }} onKeyDown={e => {
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !composing(e)) { e.preventDefault(); void save(); }
    }}>
      <SettingsRow id="quick-label" label={t("settings.q.label")} description={t("settings.q.labelDescription")} error={labelError}>
        <input id="quick-label" className="input" autoFocus value={draft.label} disabled={saving} onChange={e => patch({ label: e.target.value })} />
        <Counter count={labelLength} max={80} />
      </SettingsRow>
      <SettingsRow id="quick-kind" label={t("settings.q.kind")} description={t("settings.q.kindDescription")}>
        <Segmented label={t("settings.q.kind")} value={draft.action} disabled={saving} options={[
          { value: "terminal_command", label: t("settings.q.terminal") }, { value: "agent_prompt", label: t("settings.q.agentPrompt") },
        ]} onChange={action => patch({ action })} />
      </SettingsRow>
      {terminal ? <>
        <SettingsRow id="quick-command" label={t("settings.q.command")} description={t("settings.q.commandDescription")} error={bodyError}>
          <textarea id="quick-command" className="textarea quick-mono" rows={4} placeholder={t("settings.q.commandPlaceholder")} value={draft.command} disabled={saving} onChange={e => patch({ command: e.target.value })} />
          <Counter count={bodyLength} max={bodyMax} />
        </SettingsRow>
        <SettingsRow id="quick-enter" label={t("settings.q.enter")} description={t("settings.q.enterDescription")}>
          <Switch id="quick-enter" aria-label={t("settings.q.enter")} checked={draft.append_enter} disabled={saving} onCheckedChange={append_enter => patch({ append_enter })} />
        </SettingsRow>
      </> : <>
        <SettingsRow id="quick-agent" label={t("settings.q.agent")} description={t("settings.q.agentDescription")}>
          <Segmented label={t("settings.q.agent")} value={draft.agent} disabled={saving} options={[
            { value: "claude", label: t("agent.claude") }, { value: "codex", label: t("agent.codex") },
          ]} onChange={agent => patch({ agent })} />
        </SettingsRow>
        <SettingsRow id="quick-prompt" label={t("settings.q.prompt")} description={t("settings.q.promptDescription")} error={bodyError}>
          <textarea id="quick-prompt" className="textarea" rows={4} placeholder={t("settings.q.promptPlaceholder")} value={draft.prompt} disabled={saving} onChange={e => patch({ prompt: e.target.value })} />
          <Counter count={bodyLength} max={bodyMax} />
        </SettingsRow>
      </>}
      <SettingsRow id="quick-scope" label={t("settings.q.scope")} description={t("settings.q.scopeDescription")} error={validScope ? undefined : t("settings.q.chooseProject")}>
        <select id="quick-scope" className="select" value={scopeValue(draft.scope)} disabled={saving} onChange={e => patch({ scope: scopeFrom(e.target.value) })}>
          <ScopeOptions />
          {!validScope && <option value={scopeValue(draft.scope)} disabled>{t("settings.q.missingProject")}</option>}
        </select>
      </SettingsRow>
      {error && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}
    </form>
  </Modal>;
}
