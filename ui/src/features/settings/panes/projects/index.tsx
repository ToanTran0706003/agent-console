import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import type { Project } from "../../../../bindings/Project";
import type { ProjectPatch } from "../../../../bindings/ProjectPatch";
import type { ProjectConfig } from "../../../../bindings/ProjectConfig";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { useProjects } from "../../../../state/projects";
import { PROJECT_COLORS } from "../../../sidebar/colors";
import { Field } from "../../Field";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import { PrefixControl, TextControl, type SectionProps } from "../../controls";

export function ProjectsSection({ visible, projectId }: SectionProps) {
  const api = useApi();
  const t = useT();
  const projects = useProjects(s => s.projects);
  const [template, setTemplate] = useState<string | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    if (!useProjects.getState().loaded) useProjects.getState().load(api).catch(e => { if (live) setError(errorText(e)); });
    api.appInfo().then(i => { if (live) setTemplate(i.default_ledger_template); }, e => { if (live) setError(errorText(e)); });
    return () => { live = false; };
  }, [api]);
  const project = projects.find(p => p.id === projectId) ?? projects[0];
  return <>
    {error && <p role="alert">{error}</p>}
    {project && <div id="settings-project-panel"><ProjectFields key={project.id} project={project} template={template} visible={visible} /></div>}
  </>;
}

function ProjectFields({ project: p, template, visible }: SectionProps & { project: Project; template: string | null }) {
  const api = useApi();
  const t = useT();
  const [errors, setErrors] = useState<Record<string, string>>({});
  const save = async (id: string, patch: ProjectPatch) => {
    try {
      const updated = await api.projectUpdate(p.id, patch);
      // The normal event wire also updates this store; retain other projects if this is mounted alone.
      useProjects.getState().setAll(useProjects.getState().projects.map(project => project.id === updated.id ? updated : project));
      setErrors(e => ({ ...e, [id]: "" })); return true;
    } catch (e) { setErrors(old => ({ ...old, [id]: errorText(e) })); return false; }
  };
  const config = (id: string, patch: Partial<ProjectConfig>) => {
    const current = useProjects.getState().projects.find(project => project.id === p.id)?.config ?? p.config;
    return save(id, { config: { ...current, ...patch } });
  };
  const ledger = p.config.ledger;
  return <>
    {visible("projects.name") && <Field id="projects.name" label={t("settings.projects.name")} error={errors["projects.name"]}><TextControl id="projects.name" value={p.name} save={name => save("projects.name", { name })} /></Field>}
    {visible("projects.color") && <Field id="projects.color" label={t("settings.projects.color")} error={errors["projects.color"]}><div id="projects.color" role="group" aria-label={t("settings.projects.color")} className="settings-swatches">{PROJECT_COLORS.map((color, i) => <Tooltip key={color} content={t("project.color", { n: i + 1 })}><button type="button" className="btn btn-outline btn-icon-xs settings-swatch" aria-label={t("project.color", { n: i + 1 })} aria-pressed={p.color === color} style={{ backgroundColor: color }} onClick={() => void save("projects.color", { color })} /></Tooltip>)}</div></Field>}
    {visible("projects.prefix") && <PrefixControl id="projects.prefix" labelKey="settings.projects.prefix" value={p.config.branch_prefix} save={prefix => config("projects.prefix", { branch_prefix: prefix })} error={errors["projects.prefix"]} />}
    {visible("projects.ticket") && <Field id="projects.ticket" label={t("settings.projects.ticket")} error={errors["projects.ticket"]}><TextControl id="projects.ticket" value={p.config.ticket_pattern ?? ""} placeholder={t("settings.projects.ticketPlaceholder")} save={text => config("projects.ticket", { ticket_pattern: text || null })} /></Field>}
    {visible("projects.ledger") && <Field id="projects.ledger" label={t("settings.projects.ledger")} error={errors["projects.ledger"]}><Switch id="projects.ledger" checked={ledger !== null} disabled={template === null} onCheckedChange={checked => void config("projects.ledger", { ledger: checked ? { path: "docs/LEDGER.md", template: template! } : null })} /></Field>}
    {ledger && <>
      {visible("projects.path") && <Field id="projects.path" label={t("settings.projects.path")} error={errors["projects.path"]}><TextControl id="projects.path" value={ledger.path} placeholder={t("settings.projects.pathPlaceholder")} save={path => config("projects.path", { ledger: { ...(useProjects.getState().projects.find(project => project.id === p.id)?.config.ledger ?? ledger), path } })} /></Field>}
      {visible("projects.template") && <Field id="projects.template" label={t("settings.projects.template")} description={t("settings.projects.templateHelp")} error={errors["projects.template"]}><TextControl id="projects.template" multiline value={ledger.template} save={text => config("projects.template", { ledger: { ...(useProjects.getState().projects.find(project => project.id === p.id)?.config.ledger ?? ledger), template: text } })} /><button type="button" className="btn btn-outline" disabled={template === null} onClick={() => void config("projects.template", { ledger: { ...ledger, template: template! } })}>{t("settings.projects.resetTemplate")}</button></Field>}
    </>}
  </>;
}

export const pane = {
  id: "projects", group: "repositories", icon: "folder", order: 0,
  titleKey: "settings.section.projects", descKey: "settings.pane.projects.description",
  entries: [
    { id: "projects.name", titleKey: "settings.projects.name" },
    { id: "projects.color", titleKey: "settings.projects.color" },
    { id: "projects.prefix", titleKey: "settings.projects.prefix", keywords: ["branch"] },
    { id: "projects.ticket", titleKey: "settings.projects.ticket" },
    { id: "projects.ledger", titleKey: "settings.projects.ledger", keywords: ["path", "template"] },
    { id: "projects.path", titleKey: "settings.projects.path", keywords: ["ledger"] },
    { id: "projects.template", titleKey: "settings.projects.template", keywords: ["ledger", "reset"] },
  ],
  Component: props => <SettingsGroup><ProjectsSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
