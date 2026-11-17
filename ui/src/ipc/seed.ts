import type { AppInfo } from "../bindings/AppInfo";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectKind } from "../bindings/ProjectKind";
import type { ScanResult } from "../bindings/ScanResult";
import type { Settings } from "../bindings/Settings";
import { PROJECT_COLORS } from "../features/sidebar/colors";

/**
 * What `FakeApi` starts from. `scans` is what `projectScanFolder` returns per folder path (any other
 * path rejects). Later milestones add `sessions`, …
 */
export type Seed = {
  settings: Settings;
  appInfo: AppInfo;
  projects: Project[];
  scans: Record<string, ScanResult>;
  hosts: Host[];
};

/** A seed project: ids are fixed (`a`, `b`, `c`; repos `a-api`, `a-mobile`, `b-main`, `c-main`) because later tests use them. */
function project(id: string, name: string, kind: ProjectKind, colour: number, repos: [id: string, name: string][]): Project {
  const root = `C:\\code\\${name.toLowerCase().replace(" ", "-")}`;
  return {
    id,
    name,
    root_path: root,
    kind,
    color: PROJECT_COLORS[colour]!,
    hidden: false,
    sort: colour,
    repos: repos.map(([repoId, repoName]) => ({
      id: repoId,
      project_id: id,
      name: repoName,
      path: kind === "group" ? `${root}\\${repoName}` : root,
      default_branch: "main",
    })),
    config: { branch_prefix: "git_username", ticket_pattern: null },
  };
}

/** `settings` equals the Rust `Settings::default()`. */
export function defaultSeed(): Seed {
  return {
    settings: {
      language: "vi",
      theme: "system",
      keep_awake: "auto",
      permission_timeout_secs: 600,
      default_agent: "claude",
      default_mode: "chat",
      notify_permission: true,
      notify_turn_done: true,
      claude_path: null,
      codex_path: null,
      worktree_root: null,
      sidebar: { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false },
    },
    appInfo: {
      version: "0.1.0",
      data_dir: "C:\\Users\\demo\\AppData\\Roaming\\com.agentconsole.app",
      git_version: "git version 2.54.0.windows.1",
      claude_version: "2.1.0 (Claude Code)",
      codex_version: "codex-cli 0.5.0",
    },
    projects: [
      project("a", "Project A", "group", 0, [["a-api", "api"], ["a-mobile", "mobile"]]),
      project("b", "Project B", "repo", 1, [["b-main", "project-b"]]),
      project("c", "Project C", "repo", 2, [["c-main", "project-c"]]),
    ],
    scans: {},
    hosts: [
      { id: "local", kind: "local", name: "DESKTOP-DEMO", distro: null, enabled: true },
      { id: "wsl:Ubuntu", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: false },
    ],
  };
}
