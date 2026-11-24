import { ErrorMessage } from "../../../../ui/ErrorState";
import { useRef, useState } from "react";
import type { Recipe } from "../../../../bindings/Recipe";
import type { SourceControlSettings } from "../../../../bindings/SourceControlSettings";
import { useT } from "../../../../i18n";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { Switch } from "../../../../ui/Switch";
import { Disclosure } from "../../primitives/Disclosure";
import { Segmented } from "../../primitives/Segmented";
import { SettingsRow } from "../../primitives/SettingsRow";
import type { SettingsContribution, SettingsEntry } from "../../registry";
import { useSettingsBlock } from "../../useSettingsBlock";
import { TextRow } from "../terminal/fields";
import "./source-control.css";

type RecipeId = keyof SourceControlSettings["recipes"];
const VARIABLES = {
  commit_message: ["basePrompt", "branch", "stagedFiles", "stagedPatch"],
  branch_name: ["basePrompt", "firstPrompt", "assistantMessage"],
} as const;
const templateId = (recipe: RecipeId, advanced: boolean) => advanced ? "git-auto-rename-branch-name-template" : `source_control.recipes.${recipe}.template`;

/** Read at the moment of a write: another control may have saved since this editor rendered. */
function currentBlock(fallback: SourceControlSettings) {
  return useSettings.getState().settings?.source_control ?? fallback;
}

function RecipeEditor({ recipe, advanced = false }: { recipe: RecipeId; advanced?: boolean }) {
  const t = useT();
  const [block, setBlock] = useSettingsBlock("source_control");
  const [draft, setDraft] = useState<Partial<Recipe>>({});
  const [saving, setSaving] = useState(false), [error, setError] = useState<string | DescribedError>("");
  const textarea = useRef<HTMLTextAreaElement>(null);
  const caretSeen = useRef(false);
  const saved = block.recipes[recipe];
  const value = { ...saved, ...draft };
  const dirty = value.agent !== saved.agent || value.args !== saved.args || value.template !== saved.template;
  const id = templateId(recipe, advanced);
  const title = t(`settings.g1.${recipe}`);

  async function save() {
    if (!dirty || saving) return;
    setSaving(true); setError("");
    const latest = currentBlock(block);
    try {
      await setBlock({ ...latest, recipes: { ...latest.recipes, [recipe]: { ...latest.recipes[recipe], ...draft } } });
      setDraft({});
    } catch (e) { setError(describeError(e)); }
    finally { setSaving(false); }
  }

  function insert(variable: string) {
    const el = textarea.current;
    const hasCaret = caretSeen.current || (el && (el.selectionStart !== 0 || el.selectionEnd !== 0));
    const start = hasCaret && el ? el.selectionStart : value.template.length;
    const end = hasCaret && el ? el.selectionEnd : start;
    const token = `{${variable}}`;
    setDraft(old => ({ ...old, template: value.template.slice(0, start) + token + value.template.slice(end) }));
    requestAnimationFrame(() => { el?.focus(); el?.setSelectionRange(start + token.length, start + token.length); });
  }

  return <fieldset className="source-control-recipe" aria-label={t("settings.g1.recipe", { name: title })} disabled={saving}>
    {!advanced && <>
      <div className="source-control-recipe-head"><h4>{title}</h4><p className="settings-description">{t(`settings.g1.${recipe}Description`)}</p></div>
      <SettingsRow id={`source_control.recipes.${recipe}.agent`} label={t("settings.g1.agent")} description={t(`settings.g1.${recipe}AgentDescription`)}>
        {/* ponytail: Rust stores custom_command but does not execute it yet; hide custom agents and git.9. */}
        <select id={`source_control.recipes.${recipe}.agent`} value={value.agent === "custom" ? "" : value.agent} onChange={e => setDraft(old => ({ ...old, agent: e.target.value as Recipe["agent"] }))}>
          {value.agent === "custom" && <option value="" disabled>{t("settings.g1.chooseAgent")}</option>}
          <option value="none">{t("settings.g1.none")}</option><option value="claude">Claude</option><option value="codex">Codex</option>
        </select>
      </SettingsRow>
      <SettingsRow id={`source_control.recipes.${recipe}.args`} label={t("settings.g1.args")} description={t(`settings.g1.${recipe}ArgsDescription`)}>
        <input id={`source_control.recipes.${recipe}.args`} spellCheck={false} value={value.args} onChange={e => setDraft(old => ({ ...old, args: e.target.value }))} />
      </SettingsRow>
    </>}
    <div className="source-control-template">
      <SettingsRow id={id} label={t(advanced ? "settings.g1.branchTemplate" : "settings.g1.template")} description={t(advanced ? "settings.g1.branchTemplateDescription" : "settings.g1.templateDescription")}>
        <textarea ref={textarea} id={id} rows={advanced ? 4 : 3} spellCheck={false} placeholder="{basePrompt}" value={value.template} onFocus={() => { caretSeen.current = true; }} onChange={e => setDraft(old => ({ ...old, template: e.target.value }))} />
        <div className="source-control-variables">{VARIABLES[recipe].map(variable => <button key={variable} type="button" className="btn btn-ghost btn-xs" aria-label={t("settings.g1.insert", { variable: `{${variable}}` })} title={t(`settings.g1.variable.${variable}`)} onMouseDown={e => e.preventDefault()} onClick={() => insert(variable)}>{`{${variable}}`}</button>)}</div>
      </SettingsRow>
    </div>
    <div className="source-control-draft-actions">
      <span role="status" className="settings-description">{t(dirty ? "settings.g1.unsaved" : "settings.g1.saved")}</span>
      {dirty && <button type="button" className="btn btn-ghost btn-sm" disabled={saving} onClick={() => { setDraft({}); setError(""); }}>{t("settings.g1.discard")}</button>}
      <button type="button" className={`btn btn-sm ${dirty ? "btn-default" : "btn-outline"}`} disabled={!dirty || saving} onClick={() => void save()}>{t(saving ? "settings.g1.saving" : "settings.g1.save")}</button>
    </div>
    {error && <div className="settings-error" role="alert"><ErrorMessage error={error} /></div>}
  </fieldset>;
}

function useSourceControlWriter() {
  const [block, setBlock] = useSettingsBlock("source_control");
  const [error, setError] = useState<string | DescribedError>(""), [saving, setSaving] = useState(false);
  const write = async (patch: Partial<SourceControlSettings>) => {
    setError(""); setSaving(true);
    try {
      await setBlock({ ...currentBlock(block), ...patch });
      return true;
    } catch (e) {
      setError(describeError(e));
      return false;
    }
    finally { setSaving(false); }
  };
  return { block, write, error, saving };
}

function SourceControlRows() {
  const t = useT();
  const { block, write, error, saving } = useSourceControlWriter();
  return <>
    <SettingsRow id="source_control.group_order" label={t("settings.g1.groupOrder")} description={t("settings.g1.groupOrderDescription")}>
      <Segmented label={t("settings.g1.groupOrder")} value={block.group_order} disabled={saving} options={[{ value: "changes_first", label: t("settings.g1.changesFirst") }, { value: "staged_first", label: t("settings.g1.stagedFirst") }]} onChange={group_order => void write({ group_order })} />
    </SettingsRow>
    <SettingsRow id="source_control.compare_base" label={t("settings.g1.compareBase")} description={t("settings.g1.compareBaseDescription")}>
      <Segmented label={t("settings.g1.compareBase")} value={block.compare_base} disabled={saving} options={[{ value: "repository_default", label: t("settings.g1.repositoryDefault") }, { value: "upstream", label: t("settings.g1.upstream") }]} onChange={compare_base => void write({ compare_base })} />
    </SettingsRow>
    <SettingsRow id="source_control.auto_rename_branch" label={t("settings.g1.autoRename")} description={t("settings.g1.autoRenameDescription")}>
      <Switch id="source_control.auto_rename_branch" checked={block.auto_rename_branch} disabled={saving} onCheckedChange={auto_rename_branch => void write({ auto_rename_branch })} />
    </SettingsRow>
    <TextRow id="source_control.ledger_model" label={t("settings.g1.ledgerModel")} description={t("settings.g1.ledgerModelDescription")}
      value={block.ledger_model} disabled={saving} onCommit={ledger_model => write({ ledger_model })} />
    <Disclosure title={t("settings.g1.advanced")}><RecipeEditor recipe="branch_name" advanced /></Disclosure>
    {error && <div className="settings-error" role="alert"><ErrorMessage error={error} /></div>}
  </>;
}

function AiRows() {
  const t = useT();
  const { block, write, error, saving } = useSourceControlWriter();
  return <>
    <SettingsRow id="source_control.ai_enabled" label={t("settings.g1.aiEnabled")} description={t("settings.g1.aiEnabledDescription")}>
      <Switch id="source_control.ai_enabled" checked={block.ai_enabled} disabled={saving} onCheckedChange={ai_enabled => void write({ ai_enabled })} />
    </SettingsRow>
    <div hidden={!block.ai_enabled}>
      <RecipeEditor recipe="commit_message" />
      <RecipeEditor recipe="branch_name" />
    </div>
    {error && <div className="settings-error" role="alert"><ErrorMessage error={error} /></div>}
  </>;
}

function NamingRow() {
  const t = useT();
  const { block, write, error, saving } = useSourceControlWriter();
  return <SettingsRow id="source_control.auto_name_session" label={t("settings.g1.autoName")} description={t("settings.g1.autoNameDescription")} error={error}>
    <Switch id="source_control.auto_name_session" checked={block.auto_name_session} disabled={saving} onCheckedChange={auto_name_session => void write({ auto_name_session })} />
  </SettingsRow>;
}

const entry = (id: string, name: string, keywords: string[]): SettingsEntry => ({ id, titleKey: `settings.g1.${name}`, descKey: `settings.g1.${name}Description`, keywords });
export const contributions: SettingsContribution[] = [
  { pane: "git", group: "settings.g1.sourceControl", order: 30, Rows: SourceControlRows, entries: [
    entry("source_control.group_order", "groupOrder", ["git.4", "staged", "changes", "order", "thứ tự", "stage"]),
    entry("source_control.compare_base", "compareBase", ["git.5", "upstream", "compare", "base", "nhánh gốc", "so sánh"]),
    entry("source_control.auto_rename_branch", "autoRename", ["git.6", "rename", "branch", "worktree", "đổi tên", "nhánh"]),
    entry("source_control.ledger_model", "ledgerModel", ["ledger", "sổ công việc", "sổ ticket", "haiku", "Claude Code"]),
    entry(templateId("branch_name", true), "branchTemplate", ["git.6a", "git.6b", "git.6c", "git.6d", "git.6e", "advanced", "template", "firstPrompt", "assistantMessage", "mẫu lệnh", "nâng cao"]),
  ] },
  { pane: "git", group: "settings.g1.aiDefaults", order: 40, Rows: AiRows, entries: [
    entry("source_control.ai_enabled", "aiEnabled", ["git.7", "AI", "actions", "tác vụ"]),
    ...(["commit_message", "branch_name"] as const).flatMap(recipe => [
      entry(`source_control.recipes.${recipe}.agent`, `${recipe}Agent`, ["git.8", "git.8a", "recipe", "agent", "claude", "codex", "tác tử"]),
      entry(`source_control.recipes.${recipe}.args`, `${recipe}Args`, ["git.8c", "arguments", "CLI", "tham số"]),
      entry(templateId(recipe, false), `${recipe}Template`, ["git.8d", "git.8e", "template", "variables", "mẫu lệnh", ...VARIABLES[recipe]]),
    ]),
  ] },
  { pane: "agents", group: "settings.g1.sessionNames", order: 20, Rows: NamingRow, entries: [entry("source_control.auto_name_session", "autoName", ["agents.20", "chat.23", "session", "chat", "tab", "name", "phiên", "đặt tên", "tin nhắn đầu"])] },
];
