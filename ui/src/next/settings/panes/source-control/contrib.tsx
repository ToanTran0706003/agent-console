import { ErrorMessage } from "../../../../ui/ErrorState";
import { useContext, useRef, useState } from "react";
import type { Recipe } from "../../../../bindings/Recipe";
import type { SourceControlSettings } from "../../../../bindings/SourceControlSettings";
import { useT } from "../../../../i18n";
import type { DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { composing } from "../../../../ui/hotkeys";
import { Switch } from "../../../../ui/Switch";
import { Disclosure } from "../../../../features/settings/primitives/Disclosure";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsContribution, SettingsEntry } from "../../../../features/settings/registry";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { SettingsWriteMode, useSettingsWriteError } from "../../saveSettings";
import "./source-control.css";

type RecipeId = keyof SourceControlSettings["recipes"];
type Field = keyof Recipe;
const VARIABLES = {
  commit_message: ["basePrompt", "branch", "stagedFiles", "stagedPatch"],
  branch_name: ["basePrompt", "firstPrompt", "assistantMessage"],
} as const;
const templateId = (recipe: RecipeId, advanced: boolean) => advanced ? "git-auto-rename-branch-name-template" : `source_control.recipes.${recipe}.template`;
/** What the core accepts (`settings_blocks/source_control.rs`), counted in characters as it counts them. */
const LIMIT = { template: 8000, args: 2000 } as const;

/** Read at the moment of a write: another control may have saved since this editor rendered. */
function currentBlock(fallback: SourceControlSettings) {
  return useSettings.getState().settings?.source_control ?? fallback;
}

/** Every write of the block waits for the one before it, so each one reads the block the previous one saved. */
let queue: Promise<unknown> = Promise.resolve();
function inOrder<T>(job: () => Promise<T>): Promise<T> {
  const result = queue.then(job);
  queue = result.catch(() => undefined);
  return result;
}

const without = (draft: Partial<Recipe>, field: Field) => {
  const next = { ...draft };
  delete next[field];
  return next;
};

/** The agent saves when chosen; the arguments and the template save on blur or Enter, like every other text setting (S-SE-1). */
function RecipeEditor({ recipe, advanced = false }: { recipe: RecipeId; advanced?: boolean }) {
  const t = useT();
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const [block, setBlock] = useSettingsBlock("source_control");
  const [draft, setDraft] = useState<Partial<Recipe>>({});
  const startedFrom = useRef<Partial<Record<Field, string>>>({});
  const [pending, setPending] = useState<Partial<Record<Field, boolean>>>({});
  const [errors, setErrors] = useState<Partial<Record<Field, string | DescribedError>>>({});
  /** The newest write of each field, as an object: a write compares its own object with it, so an older one that ends later does not clear it, show its error or end the busy state. */
  const inflight = useRef<Partial<Record<Field, { text: string }>>>({});
  const textarea = useRef<HTMLTextAreaElement>(null);
  const caretSeen = useRef(false);
  const saved = block.recipes[recipe];
  const value = { ...saved, ...draft };
  const id = templateId(recipe, advanced);
  const title = t(`settings.g1.${recipe}`);

  const changed = (field: Field) => nextUi && !pending[field] && draft[field] !== undefined && saved[field] !== startedFrom.current[field] && saved[field] !== draft[field];
  const displayError = (field: Field) => changed(field) ? t("next.settings.conflict") : errors[field];
  const edit = (field: Field, text: string) => {
    if (draft[field] === undefined) startedFrom.current[field] = saved[field];
    setDraft(old => ({ ...old, [field]: text }));
    setErrors(old => ({ ...old, [field]: "" }));
  };
  /** The core's own limits, so a value it would refuse is never sent. A blank template is refused too: autosave has no Save click to stop a slip. */
  const problem = (field: Field, text: string) => {
    const length = Array.from(text).length;
    if (field === "template" && !text.trim()) return t("settings.look18.templateRequired");
    if (field === "template" && length > LIMIT.template) return t("settings.look18.templateTooLong", { max: LIMIT.template });
    if (field === "args" && length > LIMIT.args) return t("settings.look18.argsTooLong", { max: LIMIT.args });
    return "";
  };
  /** Saves one field; the rest of the block is whatever is stored when the write runs. A refused write keeps the draft and the error, and the next blur or Enter tries again. */
  async function commit(field: Field, text: string) {
    if (changed(field)) return;
    const running = inflight.current[field];
    if (running?.text === text) return;
    // `saved` is not the last word while a write of this field is in flight (a select can change meanwhile): the stored value chosen again is a change then, queued behind it.
    if (!running && text === saved[field]) { setDraft(old => without(old, field)); return; }
    const message = problem(field, text);
    if (message) { setErrors(old => ({ ...old, [field]: message })); return; }
    const mine = { text };
    inflight.current[field] = mine;
    setPending(old => ({ ...old, [field]: true }));
    setErrors(old => ({ ...old, [field]: "" }));
    try {
      await inOrder(async () => {
        const latest = currentBlock(block);
        await setBlock({ ...latest, recipes: { ...latest.recipes, [recipe]: { ...latest.recipes[recipe], [field]: text } } });
      });
      setDraft(old => old[field] === text ? without(old, field) : old);
    } catch (e) {
      if (inflight.current[field] === mine) setErrors(old => ({ ...old, [field]: writeError(e) }));
    } finally {
      if (inflight.current[field] === mine) {
        delete inflight.current[field];
        setPending(old => ({ ...old, [field]: false }));
      }
    }
  }
  const onEnter = (field: Field, allowNewLine: boolean) => (e: React.KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    if (composing(e)) return;
    if (e.key === "Escape" && nextUi && draft[field] !== undefined) {
      e.preventDefault();
      setDraft(old => without(old, field));
      setErrors(old => ({ ...old, [field]: "" }));
      return;
    }
    if (e.key !== "Enter" || (allowNewLine && e.shiftKey)) return;
    e.preventDefault();
    void commit(field, e.currentTarget.value);
  };

  function insert(variable: string) {
    const el = textarea.current;
    const hasCaret = caretSeen.current || (el && (el.selectionStart !== 0 || el.selectionEnd !== 0));
    const start = hasCaret && el ? el.selectionStart : value.template.length;
    const end = hasCaret && el ? el.selectionEnd : start;
    const token = `{${variable}}`;
    edit("template", value.template.slice(0, start) + token + value.template.slice(end));
    requestAnimationFrame(() => { el?.focus(); el?.setSelectionRange(start + token.length, start + token.length); });
  }

  return <fieldset className="source-control-recipe" aria-label={t("settings.g1.recipe", { name: title })}>
    {!advanced && <>
      <div className="source-control-recipe-head"><h4>{title}</h4><p className="settings-description">{t(`settings.g1.${recipe}Description`)}</p></div>
      <SettingsRow id={`source_control.recipes.${recipe}.agent`} label={t("settings.g1.agent")} description={t(`settings.g1.${recipe}AgentDescription`)} error={displayError("agent")}>
        {/* ponytail: Rust stores custom_command but does not execute it yet; hide custom agents and git.9. */}
        <select id={`source_control.recipes.${recipe}.agent`} value={value.agent === "custom" ? "" : value.agent} aria-busy={pending.agent || undefined}
          onChange={e => { const agent = e.target.value as Recipe["agent"]; edit("agent", agent); void commit("agent", agent); }}>
          {value.agent === "custom" && <option value="" disabled>{t("settings.g1.chooseAgent")}</option>}
          <option value="none">{t("settings.g1.none")}</option><option value="claude">Claude</option><option value="codex">Codex</option>
        </select>
      </SettingsRow>
      <SettingsRow id={`source_control.recipes.${recipe}.args`} label={t("settings.g1.args")} description={t(`settings.g1.${recipe}ArgsDescription`)} error={displayError("args")}>
        <input id={`source_control.recipes.${recipe}.args`} spellCheck={false} value={value.args} readOnly={pending.args} aria-busy={pending.args || undefined} data-local-escape={nextUi && draft.args !== undefined ? "" : undefined}
          onChange={e => edit("args", e.target.value)} onBlur={e => void commit("args", e.currentTarget.value)} onKeyDown={onEnter("args", false)} />
      </SettingsRow>
    </>}
    <div className="source-control-template">
      <SettingsRow id={id} label={t(advanced ? "settings.g1.branchTemplate" : "settings.g1.template")} description={t(advanced ? "settings.g1.branchTemplateDescription" : "settings.g1.templateDescription")} error={displayError("template")}>
        <textarea ref={textarea} id={id} rows={advanced ? 4 : 3} spellCheck={false} placeholder="{basePrompt}" value={value.template} readOnly={pending.template} aria-busy={pending.template || undefined} data-local-escape={nextUi && draft.template !== undefined ? "" : undefined}
          onFocus={() => { caretSeen.current = true; }} onChange={e => edit("template", e.target.value)}
          onBlur={e => void commit("template", e.currentTarget.value)} onKeyDown={onEnter("template", true)} />
        <div className="source-control-variables">{VARIABLES[recipe].map(variable => <button key={variable} type="button" className="btn btn-ghost btn-xs" aria-label={t("settings.g1.insert", { variable: `{${variable}}` })} title={t(`settings.g1.variable.${variable}`)} onMouseDown={e => e.preventDefault()} onClick={() => insert(variable)}>{`{${variable}}`}</button>)}</div>
      </SettingsRow>
    </div>
  </fieldset>;
}

export function useSourceControlWriter() {
  const writeError = useSettingsWriteError();
  const [block, setBlock] = useSettingsBlock("source_control");
  const [error, setError] = useState<string | DescribedError>(""), [saving, setSaving] = useState(false);
  const write = async (patch: Partial<SourceControlSettings>) => {
    setError(""); setSaving(true);
    try {
      await inOrder(() => setBlock({ ...currentBlock(block), ...patch }));
      return true;
    } catch (e) {
      setError(writeError(e));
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

export function NamingRow() {
  const t = useT();
  const { block, write, error, saving } = useSourceControlWriter();
  return <SettingsRow id="source_control.auto_name_session" label={t("settings.g1.autoName")} description={t("settings.g1.autoNameDescription")} error={error}>
    <Switch id="source_control.auto_name_session" checked={block.auto_name_session} disabled={saving} onCheckedChange={auto_name_session => void write({ auto_name_session })} />
  </SettingsRow>;
}

const entry = (id: string, name: string, keywords: string[]): SettingsEntry => ({ id, titleKey: `settings.g1.${name}`, descKey: `settings.g1.${name}Description`, keywords });
export const namingEntries = [entry("source_control.auto_name_session", "autoName", ["agents.20", "chat.23", "session", "chat", "tab", "name", "phiên", "đặt tên", "tin nhắn đầu"])];
export const contributions: SettingsContribution[] = [
  { pane: "git", group: "settings.g1.sourceControl", order: 30, Rows: SourceControlRows, entries: [
    entry("source_control.group_order", "groupOrder", ["git.4", "staged", "changes", "order", "thứ tự", "stage"]),
    entry("source_control.compare_base", "compareBase", ["git.5", "upstream", "compare", "base", "nhánh gốc", "so sánh"]),
    entry("source_control.auto_rename_branch", "autoRename", ["git.6", "rename", "branch", "worktree", "đổi tên", "nhánh"]),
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
];
