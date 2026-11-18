import { useAccounts, statusKey } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";

export const SETUP_STEPS = ["tools", "signin", "agent", "project", "notify", "setup-script", "parallel"] as const;
export type SetupStep = typeof SETUP_STEPS[number];

/** Completion is a view of live app state, never a saved checklist or interaction history. */
export function useSetupProgress() {
  const info = useAccounts(s => s.appInfo);
  const accounts = useAccounts(s => s.list);
  const status = useAccounts(s => s.status);
  const projects = useProjects(s => s.projects);
  const sessions = useSessions(s => s.byId);
  const settings = useSettings(s => s.settings);
  const complete: Record<SetupStep, boolean> = {
    tools: !!info?.git_version && !!(info.claude_version || info.codex_version),
    signin: (["claude", "codex"] as const).some(provider => {
      const active = accounts.find(a => a.provider === provider && a.is_default);
      const entry = status[statusKey(provider, active?.config_dir ?? null)];
      return typeof entry === "object" && entry.state === "logged_in";
    }),
    agent: (settings?.default_agent === "claude" || settings?.default_agent === "codex") && !!info?.[`${settings.default_agent}_version`],
    project: projects.some(p => !p.hidden),
    notify: settings?.notifications.enabled === true && settings.notify_permission === true && settings.notify_turn_done === true,
    "setup-script": projects.some(p => p.config.workflow.setup_script.trim().length > 0),
    parallel: Object.values(sessions).filter(s => s.worktree !== null).length >= 2,
  };
  return { complete, done: SETUP_STEPS.filter(id => complete[id]).length, total: SETUP_STEPS.length };
}
