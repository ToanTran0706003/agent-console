import { ErrorMessage } from "../../../../ui/ErrorState";
import { requireSettingsOnline, SettingsWriteMode, useSettingsWriteError } from "../../saveSettings";
import type { SettingsPane } from "../../../settingsSections";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useContext, useEffect, useRef, useState } from "react";
import type { Project } from "../../../../bindings/Project";
import type { ProjectPatch } from "../../../../bindings/ProjectPatch";
import type { ProjectConfig } from "../../../../bindings/ProjectConfig";
import type { ProjectWorkflow } from "../../../../bindings/ProjectWorkflow";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useProjects } from "../../../../state/projects";
import { PROJECT_COLOR_CHOICES, projectDisplayColor, projectSwatchName } from "../../../../features/sidebar/colors";
import { Field } from "../../Field";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import { ProjectEditor, ProjectWriteLock } from "../../../Projects";
import { TextControl, type SectionProps } from "../../../SettingsFields";
import { TicketRow } from "./ticket";
import { IconRow, WorkflowFields } from "./workflow";
import { entry } from "./contrib";
import { useSourceControlWriter } from "../source-control/contrib";
import { TextRow } from "../terminal/fields";
import "./projects.css";

export function ProjectsSection({ visible, projectId }: SectionProps) {
  const api = useApi();
  const projects = useProjects(s => s.projects);
  const nextUi = useContext(SettingsWriteMode);
  const [template, setTemplate] = useState<string | null>(null);
  const [error, setError] = useState<string | DescribedError>("");
  useEffect(() => {
    let live = true;
    if (!nextUi && !useProjects.getState().loaded) useProjects.getState().load(api).catch(e => { if (live) setError(describeError(e)); });
    api.appInfo().then(i => { if (live) setTemplate(i.default_ledger_template); }, e => { if (live) setError(describeError(e)); });
    return () => { live = false; };
  }, [api, nextUi]);
  const selected = projects.find(p => p.id === projectId);
  const project = nextUi ? selected : selected ?? projects[0];
  return <>
    {error && <div role="alert"><ErrorMessage error={error} /></div>}
    {project && <div id="settings-project-panel" className="g2-settings"><ProjectFields key={project.id} project={project} template={template} visible={visible} /></div>}
  </>;
}

function ProjectFields({ project: p, template, visible }: SectionProps & { project: Project; template: string | null }) {
  const api = useApi();
  const t = useT();
  const ledgerModel = useSourceControlWriter();
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const nextUi = useContext(SettingsWriteMode);
  const projectWrite = useContext(ProjectWriteLock);
  const writeError = useSettingsWriteError();
  const queue = useRef(Promise.resolve());
  const [customPrefix, setCustomPrefix] = useState(typeof p.config.branch_prefix === "object");
  const prefixRevision = useRef(0);
  const save = (id: string, patch: ProjectPatch | ((latest: Project) => ProjectPatch)) => {
    const write = async () => {
      try {
        const latest = useProjects.getState().projects.find(project => project.id === p.id);
        if (nextUi && !latest) return false;
        if (nextUi) requireSettingsOnline();
        const updated = await api.projectUpdate(p.id, typeof patch === "function" ? patch(latest ?? p) : patch);
        useProjects.getState().setAll(useProjects.getState().projects.map(project => project.id === updated.id ? updated : project));
        setErrors(e => ({ ...e, [id]: "" })); return true;
      } catch (e) { setErrors(old => ({ ...old, [id]: writeError(e) })); return false; }
    };
    if (projectWrite) {
      if (!projectWrite.lock(true)) return Promise.resolve(false);
      return write().finally(() => projectWrite.lock(false));
    }
    const result = queue.current.then(write);
    queue.current = result.then(() => {});
    return result;
  };
  const config = (id: string, patch: Partial<ProjectConfig>) => {
    return save(id, latest => ({ config: { ...latest.config, ...patch } }));
  };
  const workflow = (id: string, patch: Partial<ProjectWorkflow> | ((latest: ProjectWorkflow) => Partial<ProjectWorkflow>)) => save(id, latest => ({ config: { ...latest.config,
    workflow: { ...latest.config.workflow, ...(typeof patch === "function" ? patch(latest.config.workflow) : patch) },
  } }));
  const ledger = p.config.ledger;
  /** The pressed choice is the colour the sidebar draws; an old stored colour stays stored until one is chosen. */
  const shownColor = projectDisplayColor(p.color);
  const saveName = (name: string) => {
    const value = projectWrite ? name.trim() : name;
    return projectWrite && !value ? Promise.resolve(false) : save("projects.name", { name: value });
  };
  const identity = <>
    {visible("projects.name") && <Field id="projects.name" label={t("settings.projects.name")} description={t("settings.g2.nameDescription")} error={errors["projects.name"]}><TextControl id="projects.name" value={p.name} save={saveName} /></Field>}
    {visible("projects.color") && <Field id="projects.color" label={t("settings.projects.color")} description={t("settings.g2.colorDescription")} error={errors["projects.color"]}><div id="projects.color" role="group" aria-label={t("settings.projects.color")} className="settings-swatches">{PROJECT_COLOR_CHOICES.map((color, i) => {
      const label = color ? t("project.color", { n: i }) : t("settings.look18.noColor");
      return <Tooltip key={color || "none"} content={label}><button type="button" className={`btn btn-outline btn-icon-xs settings-swatch${color ? "" : " settings-swatch-none"}`} aria-label={label} aria-pressed={color === shownColor} data-project-swatch={projectSwatchName(color)} onClick={() => void save("projects.color", { color })} /></Tooltip>;
    })}</div></Field>}
    {visible("projects.icon") && <IconRow project={p} errors={errors} save={workflow} />}
  </>;
  const branchFields = <>
    {visible("projects.prefix") && <Field id="projects.prefix" label={t("settings.projects.prefix")} description={t("settings.g2.projectPrefixDescription")} error={errors["projects.prefix"]}>
      <select id="projects.prefix" className="select" value={customPrefix ? "custom" : typeof p.config.branch_prefix === "string" ? p.config.branch_prefix : "custom"} onChange={e => { prefixRevision.current++; const next = e.target.value; setCustomPrefix(next === "custom"); if (next !== "custom") void config("projects.prefix", { branch_prefix: next as "none" | "git_username" }); }}>
        <option value="git_username">{t("settings.g2.username")}</option><option value="custom">{t("settings.g2.custom")}</option><option value="none">{t("settings.g2.none")}</option>
      </select>
      {customPrefix && <TextControl id="projects.prefix-custom" label={t("settings.g2.customPrefix")} value={typeof p.config.branch_prefix === "object" ? p.config.branch_prefix.custom : ""} save={async custom => {
        const revision = prefixRevision.current;
        try { if (await api.branchPrefixCheck(custom)) { setErrors(old => ({ ...old, "projects.prefix": t("settings.g2.prefixInvalid") })); return false; } }
        catch (error) { setErrors(old => ({ ...old, "projects.prefix": describeError(error) })); return false; }
        if (revision !== prefixRevision.current) return false;
        return config("projects.prefix", { branch_prefix: { custom } });
      }} />}
    </Field>}
    {visible("projects.ticket") && <TicketRow pattern={p.config.ticket_pattern} error={errors["projects.ticket"]} save={ticket_pattern => config("projects.ticket", { ticket_pattern })} />}
  </>;
  const workflowAndLedger = <>
    <WorkflowFields project={p} errors={errors} save={workflow} />
    <SettingsGroup title={t("settings.look18.ledger")}>
    {visible("source_control.ledger_model") && <TextRow id="source_control.ledger_model" label={t("settings.g1.ledgerModel")} description={t("settings.look14.ledgerModelDescription")}
      value={ledgerModel.block.ledger_model} disabled={ledgerModel.saving} error={ledgerModel.error} onCommit={ledger_model => ledgerModel.write({ ledger_model })} />}
    {visible("projects.ledger") && <Field id="projects.ledger" label={t("settings.projects.ledger")} description={t("settings.g2.ledgerDescription")} error={errors["projects.ledger"]}><Switch id="projects.ledger" checked={ledger !== null} disabled={template === null} onCheckedChange={checked => void config("projects.ledger", { ledger: checked ? { path: "docs/LEDGER.md", template: template! } : null })} /></Field>}
    {ledger && <>
      {visible("projects.path") && <Field id="projects.path" label={t("settings.projects.path")} description={t("settings.g2.ledgerPathDescription")} error={errors["projects.path"]}><TextControl id="projects.path" value={ledger.path} placeholder={t("settings.projects.pathPlaceholder")} save={path => config("projects.path", { ledger: { ...(useProjects.getState().projects.find(project => project.id === p.id)?.config.ledger ?? ledger), path } })} /></Field>}
      {visible("projects.template") && <Field id="projects.template" label={t("settings.projects.template")} description={t("settings.projects.templateHelp")} error={errors["projects.template"]}><TextControl id="projects.template" multiline value={ledger.template} save={text => config("projects.template", { ledger: { ...(useProjects.getState().projects.find(project => project.id === p.id)?.config.ledger ?? ledger), template: text } })} /><button type="button" className="btn btn-outline btn-sm" disabled={template === null} onClick={() => void config("projects.template", { ledger: { ...ledger, template: template! } })}>{t("settings.projects.resetTemplate")}</button></Field>}
    </>}
    </SettingsGroup>
  </>;
  if (!projectWrite) return <>
    <SettingsGroup title={t("settings.g2.identity")}>{identity}{branchFields}</SettingsGroup>
    {workflowAndLedger}
  </>;
  return <ProjectEditor project={p} write={projectWrite}
    identity={<fieldset className="project-fields" disabled={projectWrite.busy}>
      <SettingsGroup title={t("settings.g2.identity")}>{identity}</SettingsGroup>
    </fieldset>}
    configuration={<fieldset className="project-fields" disabled={projectWrite.busy}>
      <SettingsGroup title={t("settings.g2.branchNames")}>{branchFields}</SettingsGroup>
      {workflowAndLedger}
      <SettingsGroup title={t("next.projects.sidebar")}>
        <Field id="projects.hidden" label={t("project.hide")} error={errors["projects.hidden"]}>
          <Switch id="projects.hidden" checked={p.hidden} onCheckedChange={hidden => void save("projects.hidden", { hidden })} />
        </Field>
      </SettingsGroup>
    </fieldset>} />;
}

export const pane = {
  id: "projects", group: "repositories", icon: "folder", order: 0,
  titleKey: "settings.section.projects", descKey: "settings.pane.projects.description",
  entries: [
    { id: "source_control.ledger_model", titleKey: "settings.g1.ledgerModel", descKey: "settings.look14.ledgerModelDescription", keywords: ["ledger", "sổ công việc", "sổ ticket", "haiku", "Claude Code"] },
    { id: "projects.name", titleKey: "settings.projects.name", descKey: "settings.g2.nameDescription", keywords: ["name", "tên dự án"] },
    { id: "projects.color", titleKey: "settings.projects.color", descKey: "settings.g2.colorDescription", keywords: ["color", "màu sắc"] },
    { id: "projects.prefix", titleKey: "settings.projects.prefix", descKey: "settings.g2.projectPrefixDescription", keywords: ["branch prefix", "tiền tố nhánh"] },
    { id: "projects.ticket", titleKey: "settings.projects.ticket", descKey: "settings.g2.ticketDescription", keywords: ["ticket pattern", "mã công việc"] },
    { id: "projects.ledger", titleKey: "settings.projects.ledger", descKey: "settings.g2.ledgerDescription", keywords: ["ledger", "lịch sử"] },
    { id: "projects.path", titleKey: "settings.projects.path", descKey: "settings.g2.ledgerPathDescription", keywords: ["ledger path", "đường dẫn"] },
    { id: "projects.template", titleKey: "settings.projects.template", descKey: "settings.projects.templateHelp", keywords: ["ledger template", "mẫu lịch sử"] },
    entry("projects.icon", "icon", "iconDescription", ["project icon", "biểu tượng dự án"]),
    entry("projects.base", "base", "baseDescription", ["base branch", "nhánh gốc"]),
    entry("projects.worktreeRoot", "projectRoot", "projectRootDescription", ["worktree location", "thư mục riêng"]),
    entry("projects.setup", "setup", "setupDescription", ["setup script", "script thiết lập"]),
    entry("projects.policy", "policy", "policyDescription", ["setup policy", "hỏi trước khi chạy"]),
    entry("projects.wait", "wait", "waitDescription", ["wait for setup", "chờ thiết lập"]),
    entry("projects.archive", "archive", "archiveDescription", ["archive script", "script trước khi xoá"]),
    entry("projects.paths", "paths", "pathsDescription", ["shared paths", "đường dẫn dùng chung"]),
    entry("projects.trust", "trust", "trustDescription", ["workspace trust", "độ tin cậy"]),
  ],
  Component: ProjectsSection,
} satisfies SettingsPane;
