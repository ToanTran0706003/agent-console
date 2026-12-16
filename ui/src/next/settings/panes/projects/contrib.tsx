import { useEffect, useRef, useState } from "react";
import type { AgentModel } from "../../../../bindings/AgentModel";
import type { BranchPrefix } from "../../../../bindings/BranchPrefix";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSessions } from "../../../../state/sessions";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import type { PreferenceProps } from "../../../../features/settings/controls";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import type { SettingsContribution, SettingsEntry } from "../../../../features/settings/registry";
import { DraftRow, useWorktreeEditor } from "./fields";
import { composing } from "../../../../ui/hotkeys";
import "./projects.css";

export const entry = (id: string, key: string, description: string, keywords: string[]): SettingsEntry => ({ id, titleKey: `settings.g2.${key}`, descKey: `settings.g2.${description}`, keywords });

function BranchRows({ settings, save: saveSettings, errors: settingsErrors }: PreferenceProps) {
  const t = useT(), api = useApi();
  const { value, save, errors } = useWorktreeEditor();
  const prefix = settings.default_branch_prefix;
  const [mode, setMode] = useState(typeof prefix === "object" ? "custom" : prefix);
  const [draft, setDraft] = useState(typeof prefix === "object" ? prefix.custom : "");
  const [issue, setIssue] = useState<string | DescribedError>("");
  const [preview, setPreview] = useState("");
  const prefixRevision = useRef(0);
  const prefixQueue = useRef(Promise.resolve());
  useEffect(() => { setMode(typeof prefix === "object" ? "custom" : prefix); setDraft(typeof prefix === "object" ? prefix.custom : ""); }, [prefix]);
  useEffect(() => {
    let live = true;
    if (mode !== "custom") { setIssue(""); return; }
    api.branchPrefixCheck(draft).then(result => { if (live) setIssue(result ? t("settings.g2.prefixInvalid") : ""); }, error => { if (live) setIssue(describeError(error)); });
    return () => { live = false; };
  }, [api, mode, draft, t]);
  useEffect(() => {
    let live = true;
    setPreview("");
    api.branchNamePreview(null).then(text => { if (live) setPreview(text); }, error => { if (live) setIssue(describeError(error)); });
    return () => { live = false; };
  }, [api, prefix]);
  const persist = async (next: BranchPrefix) => {
    const revision = prefixRevision.current;
    if (typeof next === "object") {
      try { if (await api.branchPrefixCheck(next.custom)) { if (revision === prefixRevision.current) setIssue(t("settings.g2.prefixInvalid")); return; } }
      catch (error) { if (revision === prefixRevision.current) setIssue(describeError(error)); return; }
    }
    prefixQueue.current = prefixQueue.current.then(async () => {
      if (revision === prefixRevision.current) await saveSettings("worktree.prefix", { default_branch_prefix: next });
    });
    await prefixQueue.current;
  };
  return <div className="g2-settings">
    <SettingsRow id="worktree.prefix" label={t("settings.g2.prefix")} description={t("settings.g2.prefixDescription")} error={issue || settingsErrors["worktree.prefix"]}>
      <Segmented label={t("settings.g2.prefix")} value={mode} options={[
        { value: "git_username", label: t("settings.g2.username") }, { value: "custom", label: t("settings.g2.custom") }, { value: "none", label: t("settings.g2.none") },
      ]} onChange={next => { prefixRevision.current++; setMode(next); setIssue(""); if (next !== "custom") void persist(next as BranchPrefix); }} />
      {mode === "custom" && <input className="input" aria-label={t("settings.g2.customPrefix")} aria-invalid={!!issue} value={draft} onChange={e => { prefixRevision.current++; setDraft(e.target.value); }} onBlur={() => void persist({ custom: draft })} onKeyDown={e => { if (e.key === "Enter" && !composing(e)) { e.preventDefault(); void persist({ custom: draft }); } }} />}
      {preview && <span role="status" className="settings-description g2-preview">{t("settings.g2.preview", { example: preview })}</span>}
    </SettingsRow>
    <SettingsRow id="worktree.refresh" label={t("settings.g2.refresh")} description={t("settings.g2.refreshDescription")} error={errors["worktree.refresh"]}>
      <Switch id="worktree.refresh" checked={value.refresh_local_base} onCheckedChange={refresh_local_base => void save("worktree.refresh", { refresh_local_base })} />
    </SettingsRow>
  </div>;
}

function WorktreeRows({ settings, save: saveSettings, errors: settingsErrors }: PreferenceProps) {
  const t = useT();
  const { value, save, errors } = useWorktreeEditor();
  return <div className="g2-settings">
    <DraftRow id="worktree.root" label={t("settings.g2.root")} description={t("settings.g2.rootDescription")} placeholder={t("settings.g2.defaultRoot")} value={settings.worktree_root ?? ""} error={settingsErrors["worktree.root"]} save={text => saveSettings("worktree.root", { worktree_root: text.trim() || null })} />
    <SettingsRow id="worktree.nest" label={t("settings.g2.nest")} description={t("settings.g2.nestDescription")} error={errors["worktree.nest"]}>
      <Switch id="worktree.nest" checked={value.nest_by_project} onCheckedChange={nest_by_project => void save("worktree.nest", { nest_by_project })} />
    </SettingsRow>
  </div>;
}

export function ModelRows({ agent }: { agent: "claude" | "codex" }) {
  const t = useT(), api = useApi();
  const { value, save, errors } = useWorktreeEditor();
  const [models, setModels] = useState<AgentModel[]>([]);
  const [catalogError, setCatalogError] = useState<string | DescribedError>("");
  const [loading, setLoading] = useState(true);
  const [attempt, setAttempt] = useState(0);
  const modelSelect = useRef<HTMLSelectElement>(null);
  const focusAfterRetry = useRef(false);
  useEffect(() => {
    let live = true;
    let request = 0;
    setLoading(true); setCatalogError("");
    const load = () => {
      const current = ++request;
      void api.agentModels(agent).then(catalog => {
        if (live && current === request) { setModels(catalog); setCatalogError(""); }
      }).catch(error => { if (live && current === request) setCatalogError(describeError(error)); })
        .finally(() => { if (live && current === request) setLoading(false); });
    };
    const off = api.on("models-changed", () => load());
    load();
    return () => { live = false; off(); };
  }, [api, agent, attempt]);
  useEffect(() => {
    if (!loading && focusAfterRetry.current) {
      modelSelect.current?.focus();
      focusAfterRetry.current = false;
    }
  }, [loading]);
  const model = value.default_model[agent];
  const selected = models.find(m => model === null ? m.is_default : m.value === model);
  const efforts = selected?.supported_efforts ?? [];
  const label = t(`settings.g2.${agent}Model`), effortLabel = t("settings.look15.effortName", { agent: t(`agent.${agent}`) });
  return <>
    <SettingsRow id={`worktree.${agent}.model`} label={t("settings.look15.model")} description={t("settings.look15.modelDescription")} error={catalogError || errors.model}>
      <select ref={modelSelect} id={`worktree.${agent}.model`} className="select" aria-label={label} aria-busy={loading} disabled={loading} value={model ?? ""} onChange={e => { const next = e.target.value || null; void save("model", latest => ({ default_model: { ...latest.default_model, [agent]: next }, default_effort: { ...latest.default_effort, [agent]: null } })); }}>
        <option value="">{t(loading ? "settings.agentModels.loading" : "settings.g2.agentDefault")}</option>
        {model !== null && !models.some(m => m.value === model) && <option value={model}>{loading || catalogError ? model : t("settings.agentModels.unlisted", { model })}</option>}
        {models.map(m => <option key={m.value} value={m.value}>{m.display_name}</option>)}
      </select>
      {catalogError && <button type="button" className="btn btn-ghost btn-xs" onClick={() => { focusAfterRetry.current = true; setAttempt(n => n + 1); }}><Icon name="refresh" size={12} />{t("settings.agentModels.retry")}</button>}
    </SettingsRow>
    {(efforts.length > 0 || value.default_effort[agent] !== null) && <SettingsRow id={`worktree.${agent}.effort`} label={t("settings.look15.effort")} description={t("settings.g2.effortDescription")} error={errors.effort}>
      <select id={`worktree.${agent}.effort`} className="select" aria-label={effortLabel} value={value.default_effort[agent] ?? ""} onChange={e => { const next = e.target.value || null; void save("effort", latest => ({ default_effort: { ...latest.default_effort, [agent]: next } })); }}>
        <option value="">{t("settings.g2.agentDefault")}</option>
        {value.default_effort[agent] !== null && !efforts.includes(value.default_effort[agent]!) && <option value={value.default_effort[agent]!}>{value.default_effort[agent]}</option>}
        {efforts.map(effort => <option key={effort} value={effort}>{t(`p4.effort.${effort}`) === `p4.effort.${effort}` ? effort : t(`p4.effort.${effort}`)}</option>)}
      </select>
    </SettingsRow>}
  </>;
}

export function SessionRows() {
  const t = useT(), api = useApi();
  const { value, save, errors } = useWorktreeEditor();
  const [custom, setCustom] = useState(false), [minutes, setMinutes] = useState(String(value.idle_sleep_minutes ?? 15)), [issue, setIssue] = useState<string | DescribedError>("");
  useEffect(() => { if (!useSessions.getState().loaded) void useSessions.getState().load(api).catch(error => setIssue(describeError(error))); }, [api]);
  useEffect(() => { if (value.idle_sleep_minutes !== null) setMinutes(String(value.idle_sleep_minutes)); }, [value.idle_sleep_minutes]);
  const timer = value.idle_sleep_minutes;
  const idle = custom || (timer !== null && ![15, 30, 60].includes(timer)) ? "custom" : String(timer ?? "off");
  const commitMinutes = () => {
    const n = Number(minutes);
    if (!minutes.trim() || !Number.isInteger(n) || n < 1 || n > 1440) { setIssue(t("settings.g2.idleInvalid")); return; }
    setIssue(""); void save("idle", { idle_sleep_minutes: n });
  };
  return <div className="g2-settings">
    <SettingsRow id="worktree.resume" label={t("settings.g2.resume")} description={t("settings.g2.resumeDescription")} error={errors.resume}>
      <Switch id="worktree.resume" checked={value.auto_resume_on_restart} onCheckedChange={auto_resume_on_restart => void save("resume", { auto_resume_on_restart })} />
    </SettingsRow>
    <SettingsRow id="worktree.idle" label={t("settings.g2.idle")} description={t("settings.g2.idleDescription")} error={issue || errors.idle}>
      <select id="worktree.idle" className="select" value={idle} onChange={e => { const next = e.target.value; setCustom(next === "custom"); setIssue(""); if (next !== "custom") void save("idle", { idle_sleep_minutes: next === "off" ? null : Number(next) }); }}>
        {[["off", "off"], ["15", "minutes15"], ["30", "minutes30"], ["60", "hour"], ["custom", "custom"]].map(([v, key]) => <option key={v} value={v}>{t(`settings.g2.${key}`)}</option>)}
      </select>
      {idle === "custom" && <input className="input" type="number" min={1} max={1440} step={1} aria-label={t("settings.g2.idleMinutes")} aria-invalid={!!issue} value={minutes} onChange={e => setMinutes(e.target.value)} onBlur={commitMinutes} onKeyDown={e => { if (e.key === "Enter" && !composing(e)) { e.preventDefault(); commitMinutes(); } }} />}
    </SettingsRow>
  </div>;
}

export const sessionEntries = [
  ...(["claude", "codex"] as const).flatMap(agent => [entry(`worktree.${agent}.model`, `${agent}Model`, "modelDescription", ["default model", agent, "model mặc định"]), entry(`worktree.${agent}.effort`, `${agent}Effort`, "effortDescription", ["default effort", agent, "mức suy luận"])]),
  entry("worktree.resume", "resume", "resumeDescription", ["resume restart", "tiếp tục phiên", "khởi động lại"]),
  entry("worktree.idle", "idle", "idleDescription", ["idle sleep timer", "ngủ tự động", "không hoạt động"]),
];

export const contributions: SettingsContribution[] = [
  { pane: "git", group: "settings.g2.branchNames", order: 10, Rows: BranchRows, entries: [
    entry("worktree.prefix", "prefix", "prefixDescription", ["branch prefix", "git username", "custom", "tiền tố nhánh", "tên người dùng"]),
    entry("worktree.refresh", "refresh", "refreshDescription", ["fetch main", "base", "cập nhật nhánh chính"]),
  ] },
  { pane: "git", group: "settings.g2.worktrees", order: 20, Rows: WorktreeRows, entries: [
    entry("worktree.root", "root", "rootDescription", ["worktree location", "directory", "thư mục worktree"]),
    entry("worktree.nest", "nest", "nestDescription", ["nest group project", "gom theo dự án"]),
  ] },
];
