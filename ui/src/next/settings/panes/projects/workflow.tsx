import { useEffect, useState } from "react";
import type { Project } from "../../../../bindings/Project";
import type { ProjectWorkflow } from "../../../../bindings/ProjectWorkflow";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { Icon, type IconName } from "../../../../ui/Icon";
import { Tooltip } from "../../../../ui/Tooltip";
import { Switch } from "../../../../ui/Switch";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { DraftRow } from "./fields";
import { composing } from "../../../../ui/hotkeys";

const ICONS = ["code", "branch", "terminal", "grid"] as const satisfies readonly IconName[];
function validSharedPath(path: string) {
  return path.length > 0 && [...path].length <= 4096 && !/^[\\/]|[:\u0000-\u001f\u007f-\u009f"<>|?*]/u.test(path)
    && !path.split(/[\\/]/).some(part => !part || part === "." || part === ".." || part.toLowerCase() === ".git" || /[ .]$/.test(part));
}

export function IconRow({ project, errors, save }: { project: Project; errors: Record<string, string | DescribedError>;
  save(id: string, patch: Partial<ProjectWorkflow>): Promise<boolean>;
}) {
  const t = useT();
  const workflow = project.config.workflow;
  return <>
    <SettingsRow id="projects.icon" label={t("settings.g2.icon")} description={t("settings.g2.iconDescription")} error={errors["projects.icon"]}>
      <div className="g2-icon-picker" role="group" aria-label={t("settings.g2.icon")}>
        <Tooltip content={t("settings.g2.default")}><button type="button" className={`btn ${workflow.icon === null ? "btn-secondary" : "btn-outline"} btn-icon-sm`} aria-label={t("settings.g2.default")} aria-pressed={workflow.icon === null} onClick={() => void save("projects.icon", { icon: null })}><Icon name="folder" /></button></Tooltip>
        {ICONS.map(icon => <Tooltip key={icon} content={t(`settings.g2.icon.${icon}`)}><button type="button" className={`btn ${workflow.icon === icon ? "btn-secondary" : "btn-outline"} btn-icon-sm`} aria-label={t(`settings.g2.icon.${icon}`)} aria-pressed={workflow.icon === icon} onClick={() => void save("projects.icon", { icon })}><Icon name={icon} /></button></Tooltip>)}
      </div>
    </SettingsRow>
  </>;
}

export function WorkflowFields({ project, errors, save }: { project: Project; errors: Record<string, string | DescribedError>;
  save(id: string, patch: Partial<ProjectWorkflow> | ((current: ProjectWorkflow) => Partial<ProjectWorkflow>)): Promise<boolean>;
}) {
  const t = useT(), api = useApi();
  const workflow = project.config.workflow;
  const globalRoot = useSettings(s => s.settings?.worktree_root);
  const globalTrust = useSettings(s => s.settings?.agents_launch.trust_workspace);
  const [branches, setBranches] = useState<string[]>([]), [branchError, setBranchError] = useState<string | DescribedError>("");
  const [path, setPath] = useState(""), [pathError, setPathError] = useState("");
  const repoIds = project.repos.map(r => r.id).join("\0");
  useEffect(() => {
    let live = true;
    Promise.all(repoIds ? repoIds.split("\0").map(id => api.repoBranches(id)) : []).then(lists => { if (live) { setBranches([...new Set(lists.flat())]); setBranchError(""); } }, error => { if (live) setBranchError(describeError(error)); });
    return () => { live = false; };
  }, [api, repoIds]);
  const addPath = async () => {
    const next = path.trim();
    if (!validSharedPath(next)) { setPathError(t("settings.g2.pathInvalid")); return; }
    let limit = false;
    const ok = await save("projects.paths", latest => {
      if (latest.linked_paths.includes(next)) return {};
      if (latest.linked_paths.length >= 32) { limit = true; throw new Error(t("settings.g2.pathLimit")); }
      return { linked_paths: [...latest.linked_paths, next] };
    });
    if (limit) setPathError(t("settings.g2.pathLimit"));
    else if (ok) { setPath(""); setPathError(""); }
  };
  return <>
    <SettingsGroup title={t("settings.g2.worktrees")}>
      {project.repos.length > 0 && <SettingsRow id="projects.base" label={t("settings.g2.base")} description={t("settings.g2.baseDescription")} error={branchError || errors["projects.base"]}>
        <select id="projects.base" className="select" value={workflow.base_ref ?? ""} onChange={e => void save("projects.base", { base_ref: e.target.value || null })}>
          <option value="">{t("settings.g2.repositoryDefault")}</option>
          {workflow.base_ref && !branches.includes(workflow.base_ref) && <option value={workflow.base_ref}>{workflow.base_ref}</option>}
          {branches.map(branch => <option key={branch} value={branch}>{branch}</option>)}
        </select>
      </SettingsRow>}
      <DraftRow id="projects.worktreeRoot" label={t("settings.g2.projectRoot")} description={t("settings.g2.projectRootDescription")} placeholder={globalRoot ?? t("settings.g2.defaultRoot")} value={workflow.worktree_root ?? ""} error={errors["projects.worktreeRoot"]} save={text => save("projects.worktreeRoot", { worktree_root: text.trim() || null })} />
    </SettingsGroup>
    <SettingsGroup title={t("settings.g2.scripts")}>
      <DraftRow id="projects.setup" label={t("settings.g2.setup")} description={t("settings.g2.setupDescription")} value={workflow.setup_script} multiline error={errors["projects.setup"]} save={setup_script => save("projects.setup", { setup_script })} />
      <SettingsRow id="projects.policy" label={t("settings.g2.policy")} description={t("settings.g2.policyDescription")} error={errors["projects.policy"]}>
        <Segmented label={t("settings.g2.policy")} value={workflow.setup_policy} options={[
          { value: "ask", label: t("settings.g2.ask") }, { value: "run_by_default", label: t("settings.g2.run") }, { value: "skip_by_default", label: t("settings.g2.skip") },
        ]} onChange={setup_policy => void save("projects.policy", { setup_policy })} />
      </SettingsRow>
      <SettingsRow id="projects.wait" label={t("settings.g2.wait")} description={t("settings.g2.waitDescription")} error={errors["projects.wait"]}>
        <Switch id="projects.wait" checked={workflow.wait_for_setup} onCheckedChange={wait_for_setup => void save("projects.wait", { wait_for_setup })} />
      </SettingsRow>
      <DraftRow id="projects.archive" label={t("settings.g2.archive")} description={t("settings.g2.archiveDescription")} value={workflow.archive_script} multiline error={errors["projects.archive"]} save={archive_script => save("projects.archive", { archive_script })} />
    </SettingsGroup>
    <SettingsGroup title={t("settings.look18.sharing")}>
      <SettingsRow id="projects.paths" label={t("settings.g2.paths")} description={t("settings.g2.pathsDescription")} error={pathError || errors["projects.paths"]}>
        <div className="g2-paths">
          {workflow.linked_paths.map(linked => <span key={linked} className="g2-path">
            <Tooltip content={linked}><span className="badge badge-secondary g2-path-label" aria-label={linked}>{linked}</span></Tooltip>
            <Tooltip content={t("settings.g2.removePath", { path: linked })}><button className="btn btn-ghost btn-icon-xs" type="button" aria-label={t("settings.g2.removePath", { path: linked })} onClick={() => void save("projects.paths", latest => ({ linked_paths: latest.linked_paths.filter(p => p !== linked) }))}><Icon name="x" size={12} /></button></Tooltip>
          </span>)}
          <div className="g2-path-add">
            <input className="input" id="projects.paths" aria-label={t("settings.g2.addPathInput")} value={path} onChange={e => { setPath(e.target.value); setPathError(""); }} onKeyDown={e => { if (e.key === "Enter" && !composing(e)) { e.preventDefault(); void addPath(); } }} />
            <button className="btn btn-outline btn-sm" type="button" disabled={workflow.linked_paths.length >= 32} onClick={() => void addPath()}>{t("settings.g2.addPath")}</button>
          </div>
        </div>
      </SettingsRow>
      <SettingsRow id="projects.trust" label={t("settings.g2.trust")} description={t("settings.g2.trustDescription")} error={errors["projects.trust"]}>
        <select id="projects.trust" className="select" aria-label={t("settings.g2.trust")} value={workflow.trust_workspace === null ? "inherit" : workflow.trust_workspace ? "trust" : "untrusted"} onChange={e => void save("projects.trust", { trust_workspace: e.target.value === "inherit" ? null : e.target.value === "trust" })}>
          {/* the stored value stays null: only the words say what it inherits (the global "Tin cậy thư mục làm việc") */}
          <option value="inherit">{globalTrust === undefined ? t("settings.g2.inherit") : t(globalTrust ? "settings.look18.inheritTrusted" : "settings.look18.inheritUntrusted")}</option><option value="trust">{t("settings.g2.trusted")}</option><option value="untrusted">{t("settings.g2.untrusted")}</option>
        </select>
      </SettingsRow>
    </SettingsGroup>
  </>;
}
