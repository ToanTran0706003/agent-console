import { useRef, useState } from "react";
import type { QuickCommand } from "../../../../bindings/QuickCommand";
import type { QuickCommandScope } from "../../../../bindings/QuickCommandScope";
import { useT } from "../../../../i18n";
import { errorText } from "../../../../ipc/errorText";
import { useProjects } from "../../../../state/projects";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Modal } from "../../../../ui/Modal";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import type { PreferenceProps } from "../../controls";
import { Segmented } from "../../primitives/Segmented";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import type { SettingsPane } from "../../registry";
import { useSettingsBlock } from "../../useSettingsBlock";
import "./quick-commands.css";

const length = (value: string) => Array.from(value).length;
const scopeValue = (scope: QuickCommandScope) => scope.type === "global" ? "" : scope.project_id;
const scopeFrom = (value: string): QuickCommandScope => value ? { type: "project", project_id: value } : { type: "global" };

function ScopeOptions() {
  const t = useT();
  const projects = useProjects(s => s.projects);
  return <><option value="">{t("settings.q.global")}</option>{projects.map(project => <option key={project.id} value={project.id}>{project.name}</option>)}</>;
}

function CommandForm({ initial, editing, onClose, onSave }: { initial: QuickCommand; editing: boolean; onClose: () => void; onSave: (command: QuickCommand) => Promise<void> }) {
  const t = useT();
  const [draft, setDraft] = useState(initial);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const pending = useRef(false);
  const projects = useProjects(s => s.projects);
  const terminal = draft.action === "terminal_command";
  const labelLength = length(draft.label), commandLength = length(draft.command);
  const labelError = labelLength > 80 ? t("settings.q.labelLimit") : !draft.label.trim() ? t("settings.q.required") : "";
  const bodyError = terminal && commandLength > 4000 ? t("settings.q.commandLimit") : !(terminal ? draft.command : draft.prompt).trim() ? t("settings.q.required") : "";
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
    } catch (e) { setError(errorText(e)); }
    finally { pending.current = false; setSaving(false); }
  };
  return <Modal size="form" title={t(editing ? "settings.q.editTitle" : "settings.q.addTitle")} description={t("settings.q.formDescription")} onClose={close} footer={<>
    <button type="button" className="btn btn-outline" disabled={saving} onClick={close}>{t("common.cancel")}</button>
    <button type="submit" form="quick-command-form" className="btn btn-default" disabled={!valid || saving} aria-busy={saving}>{t("settings.q.save")}</button>
  </>}>
    <form id="quick-command-form" className="quick-form" onSubmit={e => { e.preventDefault(); void save(); }} onKeyDown={e => {
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); void save(); }
    }}>
      <SettingsRow id="quick-label" label={t("settings.q.label")} description={t("settings.q.labelDescription")} error={labelError}>
        <input id="quick-label" className="input" autoFocus value={draft.label} disabled={saving} onChange={e => patch({ label: e.target.value })} />
        <span className="quick-counter">{t("settings.q.counter", { count: labelLength, max: 80 })}</span>
      </SettingsRow>
      {/* ponytail: agent prompts cannot be launched yet (the create dialog takes no prompt), so new commands are terminal
          commands only; an agent prompt saved earlier stays editable. Show the choice again when the create prefill has a prompt. */}
      {initial.action === "agent_prompt" && <SettingsRow id="quick-kind" label={t("settings.q.kind")} description={t("settings.q.kindDescription")}>
        <Segmented label={t("settings.q.kind")} value={draft.action} disabled={saving} options={[
          { value: "terminal_command", label: t("settings.q.terminal") }, { value: "agent_prompt", label: t("settings.q.agentPrompt") },
        ]} onChange={action => patch({ action })} />
      </SettingsRow>}
      {terminal ? <>
        <SettingsRow id="quick-command" label={t("settings.q.command")} description={t("settings.q.commandDescription")} error={bodyError}>
          <textarea id="quick-command" className="textarea quick-mono" rows={4} value={draft.command} disabled={saving} onChange={e => patch({ command: e.target.value })} />
          <span className="quick-counter">{t("settings.q.counter", { count: commandLength, max: 4000 })}</span>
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
          <textarea id="quick-prompt" className="textarea" rows={4} value={draft.prompt} disabled={saving} onChange={e => patch({ prompt: e.target.value })} />
        </SettingsRow>
      </>}
      <SettingsRow id="quick-scope" label={t("settings.q.scope")} description={t("settings.q.scopeDescription")} error={validScope ? undefined : t("settings.q.chooseProject")}>
        <select id="quick-scope" className="select" value={scopeValue(draft.scope)} disabled={saving} onChange={e => patch({ scope: scopeFrom(e.target.value) })}>
          <ScopeOptions />
          {!validScope && <option value={scopeValue(draft.scope)} disabled>{t("settings.q.missingProject")}</option>}
        </select>
      </SettingsRow>
      {error && <p className="settings-error" role="alert"><Icon name="alert" size={12} />{error}</p>}
    </form>
  </Modal>;
}

export function QuickCommandsSection(_props: PreferenceProps) {
  const t = useT();
  const [block, setBlock] = useSettingsBlock("quick_commands");
  const projects = useProjects(s => s.projects);
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState("all");
  const [draft, setDraft] = useState<{ command: QuickCommand; editing: boolean } | null>(null);
  const [deleting, setDeleting] = useState<QuickCommand | null>(null);
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const [error, setError] = useState("");
  const write = async (items: QuickCommand[]) => {
    pending.current = true; setBusy(true); setError("");
    try { await setBlock({ ...block, items }); }
    finally { pending.current = false; setBusy(false); }
  };
  const scopeName = (command: QuickCommand) => command.scope.type === "global" ? t("settings.q.global") : projects.find(p => p.id === scopeValue(command.scope))?.name ?? t("settings.q.missingProject");
  const scoped = block.items.filter(command => scope === "all" || scope === scopeValue(command.scope));
  const needle = query.trim().toLocaleLowerCase();
  const items = scoped.filter(command => [command.label, command.action === "terminal_command" ? command.command : command.prompt, scopeName(command)].some(value => value.toLocaleLowerCase().includes(needle)));
  const add = () => {
    const sid = useUi.getState().currentSessionId;
    const projectId = scope !== "all" && scope ? scope : sid ? useSessions.getState().byId[sid]?.project_id : undefined;
    setDraft({ editing: false, command: { id: crypto.randomUUID(), label: "", action: "terminal_command", agent: "claude", command: "", prompt: "", append_enter: true, scope: scope === "" ? { type: "global" } : projectId && projects.some(p => p.id === projectId) ? { type: "project", project_id: projectId } : { type: "global" } } });
  };
  const duplicate = (command: QuickCommand) => {
    if (pending.current) return;
    const suffix = t("settings.q.copySuffix");
    const label = Array.from(command.label).slice(0, Math.max(0, 80 - length(suffix))).join("") + suffix;
    void write([...block.items, { ...command, id: crypto.randomUUID(), label }]).catch(e => setError(errorText(e)));
  };
  return <div className="quick-commands">
    <SettingsGroup>
      <SettingsRow id="quick-search" label={t("settings.q.search")} description={t("settings.q.searchDescription")}>
        <input id="quick-search" className="input" type="search" value={query} onChange={e => setQuery(e.target.value)} />
      </SettingsRow>
      <SettingsRow id="quick-filter" label={t("settings.q.filter")} description={t("settings.q.filterDescription")}>
        <select id="quick-filter" className="select" value={scope} onChange={e => setScope(e.target.value)}><option value="all">{t("settings.q.all")}</option><ScopeOptions /></select>
      </SettingsRow>
      <SettingsRow id="quick-add" label={t("settings.q.add")} description={t("settings.q.addDescription")}>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={add}><Icon name="plus" />{t("settings.q.add")}</button>
      </SettingsRow>
    </SettingsGroup>
    <SettingsGroup title={t("settings.q.saved")}>
      <div className="quick-list" data-row="quick-commands-list" data-settings-section="quick-commands-list">
        {items.map(command => <SettingsRow key={command.id} id={`quick-item-${command.id}`} label={command.label} description={(command.action === "terminal_command" ? command.command : command.prompt).replace(/\s+/g, " ")}>
          <Tooltip content={scopeName(command)}><span className="badge badge-secondary quick-scope" aria-label={scopeName(command)}>{scopeName(command)}</span></Tooltip>
          <div className="quick-actions">
            <Tooltip content={t("settings.q.edit", { label: command.label })}><button type="button" className="btn btn-ghost btn-xs" disabled={busy} aria-label={t("settings.q.edit", { label: command.label })} onClick={() => setDraft({ command, editing: true })}>{t("settings.q.editAction")}</button></Tooltip>
            <Tooltip content={t("settings.q.duplicate", { label: command.label })}><button type="button" className="btn btn-ghost btn-icon-xs" disabled={busy} aria-label={t("settings.q.duplicate", { label: command.label })} onClick={() => duplicate(command)}><Icon name="copy" size={12} /></button></Tooltip>
            <Tooltip content={t("settings.q.deleteItem", { label: command.label })}><button type="button" className="btn btn-ghost btn-icon-xs" disabled={busy} aria-label={t("settings.q.deleteItem", { label: command.label })} onClick={() => { setDeleting(command); setError(""); }}><Icon name="trash" size={12} /></button></Tooltip>
          </div>
        </SettingsRow>)}
        {!items.length && <p className="settings-description quick-empty" role="status">{t(!block.items.length ? "settings.q.empty" : needle ? "settings.q.noSearch" : "settings.q.noScope")}</p>}
      </div>
      {error && !deleting && <p className="settings-error" role="alert"><Icon name="alert" size={12} />{error}</p>}
    </SettingsGroup>
    {draft && <CommandForm initial={draft.command} editing={draft.editing} onClose={() => setDraft(null)} onSave={async command => {
      await write(draft.editing ? block.items.map(item => item.id === command.id ? command : item) : [...block.items, command]);
    }} />}
    {deleting && <Modal size="confirm" role="alertdialog" title={t("settings.q.deleteTitle")} description={t("settings.q.deleteDescription", { label: deleting.label })} onClose={() => { if (!pending.current) setDeleting(null); }} footer={<>
      <button type="button" className="btn btn-outline" disabled={busy} onClick={() => setDeleting(null)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => {
        if (pending.current) return;
        void write(block.items.filter(item => item.id !== deleting.id)).then(() => setDeleting(null), e => setError(errorText(e)));
      }}><Icon name="trash" />{t("settings.q.deleteAction")}</button>
    </>}>{error && <p className="settings-error" role="alert"><Icon name="alert" size={12} />{error}</p>}</Modal>}
  </div>;
}

export const pane = {
  id: "quick-commands", group: "workflows", icon: "play", order: 2,
  titleKey: "settings.q.title", descKey: "settings.q.description",
  entries: [
    { id: "quick-search", titleKey: "settings.q.search", descKey: "settings.q.searchDescription", keywords: ["search", "command", "tìm", "lệnh"] },
    { id: "quick-filter", titleKey: "settings.q.filter", descKey: "settings.q.filterDescription", keywords: ["scope", "global", "project", "phạm vi", "dự án"] },
    { id: "quick-add", titleKey: "settings.q.add", descKey: "settings.q.addDescription", keywords: ["add", "terminal", "agent prompt", "thêm", "lời nhắc"] },
    { id: "quick-commands-list", titleKey: "settings.q.saved", descKey: "settings.q.description", keywords: ["edit", "duplicate", "delete", "run", "sửa", "nhân bản", "xoá", "chạy"] },
  ],
  Component: QuickCommandsSection,
} satisfies SettingsPane;
