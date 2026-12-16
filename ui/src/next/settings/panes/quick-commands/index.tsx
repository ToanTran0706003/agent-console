import { ErrorMessage } from "../../../../ui/ErrorState";
import { useRef, useState } from "react";
import type { QuickCommand } from "../../../../bindings/QuickCommand";
import { useT } from "../../../../i18n";
import type { DescribedError } from "../../../../ipc/errorText";
import { useProjects } from "../../../../state/projects";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { ChipLabel } from "../../../../ui/ChipLabel";
import { flash } from "../../../../ui/flash";
import { Icon } from "../../../../ui/Icon";
import { Modal } from "../../../../ui/Modal";
import { Tooltip } from "../../../../ui/Tooltip";
import type { PreferenceProps } from "../../../../features/settings/controls";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { CommandForm, length, newQuickCommand, ScopeOptions, scopeValue } from "./CommandForm";
import { useSettingsWriteError } from "../../saveSettings";
import "./quick-commands.css";

/** What the item sends: the text of a terminal command, the prompt of an agent prompt. */
const textOf = (command: QuickCommand) => command.action === "terminal_command" ? command.command : command.prompt;
/** How the item runs, as a row shows it. An agent other than Codex is Claude, as the palette launches it. */
const modeKey = (command: QuickCommand) => command.action === "terminal_command" ? "settings.q.runTerminal" : command.agent === "codex" ? "settings.q.runCodex" : "settings.q.runClaude";
const MODE_KEYS = ["settings.q.runTerminal", "settings.q.runClaude", "settings.q.runCodex"];

export function QuickCommandsSection(_props: PreferenceProps) {
  const t = useT();
  const writeError = useSettingsWriteError();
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
    setDraft({ editing: false, command: newQuickCommand(scope === "" ? { type: "global" } : projectId && projects.some(p => p.id === projectId) ? { type: "project", project_id: projectId } : { type: "global" }) });
  };
  const duplicate = (command: QuickCommand) => {
    if (pending.current) return;
    const suffix = t("settings.q.copySuffix");
    const label = Array.from(command.label).slice(0, Math.max(0, 80 - length(suffix))).join("") + suffix;
    void write([...block.items, { ...command, id: crypto.randomUUID(), label }]).catch(e => setError(writeError(e)));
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
        void write(block.items.filter(item => item.id !== deleting.id)).then(() => setDeleting(null), e => setError(writeError(e)));
      }}><Icon name="trash" />{t("settings.q.deleteAction")}</button>
    </>}>{error && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}</Modal>}
  </div>;
}

export const pane = {
  id: "quick-commands", group: "agents", icon: "play", order: 4,
  titleKey: "settings.q.title", descKey: "settings.q.description",
  entries: [
    { id: "quick-search", titleKey: "settings.q.search", descKey: "settings.q.searchDescription", keywords: ["search", "command", "tìm", "lệnh"] },
    { id: "quick-filter", titleKey: "settings.q.filter", descKey: "settings.q.filterDescription", keywords: ["scope", "global", "project", "phạm vi", "dự án"] },
    { id: "quick-add", titleKey: "settings.q.add", descKey: "settings.q.addDescription", keywords: ["add", "terminal", "agent prompt", "thêm", "lời nhắc"] },
    { id: "quick-commands-list", titleKey: "settings.q.saved", descKey: "settings.q.description", keywords: ["edit", "copy", "duplicate", "delete", "run", "sửa", "sao chép", "nhân bản", "xoá", "chạy"] },
  ],
  Component: QuickCommandsSection,
} satisfies SettingsPane;
