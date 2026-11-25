import { ErrorMessage } from "../../../../ui/ErrorState";
import { useRef, useState } from "react";
import type { QuickCommand } from "../../../../bindings/QuickCommand";
import type { QuickCommandScope } from "../../../../bindings/QuickCommandScope";
import { useT } from "../../../../i18n";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useProjects } from "../../../../state/projects";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { ChipLabel } from "../../../../ui/ChipLabel";
import { flash } from "../../../../ui/flash";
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
import { composing } from "../../../../ui/hotkeys";
import "./quick-commands.css";

const length = (value: string) => Array.from(value).length;
const scopeValue = (scope: QuickCommandScope) => scope.type === "global" ? "" : scope.project_id;
const scopeFrom = (value: string): QuickCommandScope => value ? { type: "project", project_id: value } : { type: "global" };
/** What the item sends: the text of a terminal command, the prompt of an agent prompt. */
const textOf = (command: QuickCommand) => command.action === "terminal_command" ? command.command : command.prompt;
/** How the item runs, as a row shows it. An agent other than Codex is Claude, as the palette launches it. */
const modeKey = (command: QuickCommand) => command.action === "terminal_command" ? "settings.q.runTerminal" : command.agent === "codex" ? "settings.q.runCodex" : "settings.q.runClaude";
const MODE_KEYS = ["settings.q.runTerminal", "settings.q.runClaude", "settings.q.runCodex"];

function ScopeOptions() {
  const t = useT();
  const projects = useProjects(s => s.projects);
  return <><option value="">{t("settings.q.global")}</option>{projects.map(project => <option key={project.id} value={project.id}>{project.name}</option>)}</>;
}

/** "n / max characters": past the limit it also takes the error colour (the text and the message under the field say it too). */
function Counter({ count, max }: { count: number; max: number }) {
  const t = useT();
  return <span className={count > max ? "quick-counter quick-counter-over" : "quick-counter"}>{t("settings.q.counter", { count, max })}</span>;
}

function CommandForm({ initial, editing, onClose, onSave }: { initial: QuickCommand; editing: boolean; onClose: () => void; onSave: (command: QuickCommand) => Promise<void> }) {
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
  const [error, setError] = useState<string | DescribedError>("");
  const write = async (items: QuickCommand[]) => {
    pending.current = true; setBusy(true); setError("");
    try { await setBlock({ ...block, items }); }
    finally { pending.current = false; setBusy(false); }
  };
  const scopeName = (command: QuickCommand) => command.scope.type === "global" ? t("settings.q.global") : projects.find(p => p.id === scopeValue(command.scope))?.name ?? t("settings.q.missingProject");
  const scoped = block.items.filter(command => scope === "all" || scope === scopeValue(command.scope));
  const needle = query.trim().toLocaleLowerCase();
  const items = scoped.filter(command => [command.label, textOf(command), scopeName(command)].some(value => value.toLocaleLowerCase().includes(needle)));
  const modes = MODE_KEYS.map(key => t(key));
  const add = () => {
    const sid = useUi.getState().currentSessionId;
    const projectId = scope !== "all" && scope ? scope : sid ? useSessions.getState().byId[sid]?.project_id : undefined;
    setDraft({ editing: false, command: { id: crypto.randomUUID(), label: "", action: "terminal_command", agent: "claude", command: "", prompt: "", append_enter: true, scope: scope === "" ? { type: "global" } : projectId && projects.some(p => p.id === projectId) ? { type: "project", project_id: projectId } : { type: "global" } } });
  };
  const duplicate = (command: QuickCommand) => {
    if (pending.current) return;
    const suffix = t("settings.q.copySuffix");
    const label = Array.from(command.label).slice(0, Math.max(0, 80 - length(suffix))).join("") + suffix;
    void write([...block.items, { ...command, id: crypto.randomUUID(), label }]).catch(e => setError(describeError(e)));
  };
  const copyText = async (command: QuickCommand) => {
    const text = textOf(command);
    if (!text.trim()) { flash(t("settings.q.copyEmpty")); return; }
    try {
      await navigator.clipboard.writeText(text);
      flash(t("settings.q.copied"), { kind: "success" });
    } catch { flash(t("settings.q.copyFailed"), { kind: "error" }); }
  };
  return <div>
    <SettingsGroup>
      <SettingsRow id="quick-search" label={t("settings.q.search")} description={t("settings.q.searchDescription")}>
        <input id="quick-search" className="input" type="search" value={query} onChange={e => setQuery(e.target.value)} />
      </SettingsRow>
      <SettingsRow id="quick-filter" label={t("settings.q.filter")} description={t("settings.q.filterDescription")}>
        <select id="quick-filter" className="select" value={scope} onChange={e => setScope(e.target.value)}><option value="all">{t("settings.q.all")}</option><ScopeOptions /></select>
      </SettingsRow>
    </SettingsGroup>
    <SettingsGroup title={t("settings.q.saved")} action={<button type="button" className="btn btn-outline btn-sm" disabled={busy} data-row="quick-add" data-settings-section="quick-add" data-settings-search-title={t("settings.q.add")} onClick={add}><Icon name="plus" />{t("settings.q.add")}</button>}>
      <div className="quick-list" data-row="quick-commands-list" data-settings-section="quick-commands-list">
        {items.map(command => <SettingsRow key={command.id} id={`quick-item-${command.id}`} label={command.label} description={textOf(command).replace(/\s+/g, " ")}>
          <div className="quick-badges">
            <Tooltip content={scopeName(command)}><span className="badge badge-secondary quick-scope" aria-label={scopeName(command)}>{scopeName(command)}</span></Tooltip>
            <span className="badge badge-outline quick-mode"><ChipLabel value={t(modeKey(command))} options={modes} /></span>
          </div>
          <div className="quick-actions">
            <Tooltip content={t("settings.q.edit", { label: command.label })}><button type="button" className="btn btn-ghost btn-xs" disabled={busy} aria-label={t("settings.q.edit", { label: command.label })} onClick={() => setDraft({ command, editing: true })}>{t("settings.q.editAction")}</button></Tooltip>
            <Tooltip content={t("settings.q.copy", { label: command.label })}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("settings.q.copy", { label: command.label })} onClick={() => void copyText(command)}><Icon name="copy" size={12} /></button></Tooltip>
            <Tooltip content={t("settings.q.duplicate", { label: command.label })}><button type="button" className="btn btn-ghost btn-icon-xs" disabled={busy} aria-label={t("settings.q.duplicate", { label: command.label })} onClick={() => duplicate(command)}><Icon name="layers" size={12} /></button></Tooltip>
            <Tooltip content={t("settings.q.deleteItem", { label: command.label })}><button type="button" className="btn btn-ghost btn-icon-xs" disabled={busy} aria-label={t("settings.q.deleteItem", { label: command.label })} onClick={() => { setDeleting(command); setError(""); }}><Icon name="trash" size={12} /></button></Tooltip>
          </div>
        </SettingsRow>)}
        {!items.length && <p className="settings-description settings-empty" role="status">{t(!block.items.length ? "settings.q.empty" : needle ? "settings.q.noSearch" : "settings.q.noScope")}</p>}
      </div>
      {error && !deleting && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}
    </SettingsGroup>
    {draft && <CommandForm initial={draft.command} editing={draft.editing} onClose={() => setDraft(null)} onSave={async command => {
      await write(draft.editing ? block.items.map(item => item.id === command.id ? command : item) : [...block.items, command]);
    }} />}
    {deleting && <Modal size="confirm" role="alertdialog" title={t("settings.q.deleteTitle")} description={t("settings.q.deleteDescription", { label: deleting.label })} onClose={() => { if (!pending.current) setDeleting(null); }} footer={<>
      <button type="button" className="btn btn-outline" disabled={busy} onClick={() => setDeleting(null)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => {
        if (pending.current) return;
        void write(block.items.filter(item => item.id !== deleting.id)).then(() => setDeleting(null), e => setError(describeError(e)));
      }}><Icon name="trash" />{t("settings.q.deleteAction")}</button>
    </>}>{error && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}</Modal>}
  </div>;
}

export const pane = {
  id: "quick-commands", group: "workflows", icon: "play", order: 2,
  titleKey: "settings.q.title", descKey: "settings.q.description",
  entries: [
    { id: "quick-search", titleKey: "settings.q.search", descKey: "settings.q.searchDescription", keywords: ["search", "command", "tìm", "lệnh"] },
    { id: "quick-filter", titleKey: "settings.q.filter", descKey: "settings.q.filterDescription", keywords: ["scope", "global", "project", "phạm vi", "dự án"] },
    { id: "quick-add", titleKey: "settings.q.add", descKey: "settings.q.addDescription", keywords: ["add", "terminal", "agent prompt", "thêm", "lời nhắc"] },
    { id: "quick-commands-list", titleKey: "settings.q.saved", descKey: "settings.q.description", keywords: ["edit", "copy", "duplicate", "delete", "run", "sửa", "sao chép", "nhân bản", "xoá", "chạy"] },
  ],
  Component: QuickCommandsSection,
} satisfies SettingsPane;
