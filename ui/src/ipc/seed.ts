import type { AppInfo } from "../bindings/AppInfo";
import type { Settings } from "../bindings/Settings";

/** What `FakeApi` starts from. Later milestones add `projects`, `hosts`, `sessions`, … */
export type Seed = { settings: Settings; appInfo: AppInfo };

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
  };
}
