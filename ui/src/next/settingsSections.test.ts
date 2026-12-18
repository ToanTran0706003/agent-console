import { expect, it } from "vitest";
import { en, vi } from "../i18n";
import { paneEntries, settingsRegistry } from "./settingsSections";

// Registry snapshot from the Settings migration, with approved new fields. It includes package contributions.
const oldEntries = {
  "setup-guide": ["setup-guide"],
  "general": ["general.language", "general.timeout", "general.confirm_close_running", "general.confirm_delete_worktree", "general.open_in", "appearance.tray"],
  "appearance": ["general.theme", "general.scale", "appearance.font", "appearance.cardLayout", "appearance.pinned", "statusbar.usage", "statusbar.claude", "statusbar.codex", "statusbar.monitor", "appearance.cache", "appearance.ttl", "background.image", "background.fit", "background.dim", "background.panel", "background.blur", "background.paused", "background.pauseInactive"],
  "notifications": ["notify.enabled", "notify.permission", "notify.done", "notify.error", "notify.exited", "notify.focused", "notify.test"],
  "shortcuts": ["terminal-shortcut-policy", "shortcut.0", "shortcut.1", "shortcut.2", "shortcut.3", "shortcut.4", "shortcut.5", "shortcut.6", "shortcut.7", "shortcut.8", "shortcut.9", "shortcut.10", "shortcut.11", "shortcut.12", "shortcut.13", "shortcut.14", "shortcut.15", "shortcut.16", "shortcut.17", "shortcut.18", "shortcut.19", "shortcut.20", "shortcut.21", "shortcut.22", "shortcut.23", "shortcut.24", "shortcut.25", "shortcut.26", "shortcut.27", "shortcut.28", "shortcut.29", "shortcut.30", "shortcut.31", "shortcut.32"],
  "agents": ["agents.mode", "agents.default", "agents.claude.mode", "agents.codex.mode", "agents.claude.installed", "agents.codex.installed", "agents.claude", "agents.codex", "general.awake", "source_control.auto_name_session", "agents_launch.claude.args", "agents_launch.claude.env", "agents_launch.codex.args", "agents_launch.codex.env", "agents_launch.trust_workspace", "worktree.claude.model", "worktree.claude.effort", "worktree.codex.model", "worktree.codex.effort", "worktree.resume", "worktree.idle"],
  "accounts": ["accounts.import", "accounts.claude", "accounts.switch", "accounts.codex", "accounts.setup"],
  "chat": ["chat.contrast", "chat.font", "chat.size", "chat.codeSize", "chat.width", "chat.enter_queues", "chat.scroll_on_send", "chat.mark_new", "chat.turn_diffs", "chat.startModes"],
  "terminal": ["terminal.font_family", "terminal.font_weight", "terminal.font_weight_bold", "terminal.font_size", "terminal.line_height", "terminal.scroll_sensitivity", "terminal.fast_scroll_sensitivity", "terminal.padding_x", "terminal.padding_y", "terminal.max_terminals", "terminal.cursor_blink", "terminal.scroll_on_input", "terminal.copy_on_select", "terminal.copy_trims_gutter", "terminal.right_click_paste", "terminal.middle_click_paste", "terminal.allow_osc52", "terminal.select_without_shift", "terminal.use_separate_light", "terminal.bell_notify", "terminal.min_contrast", "terminal.cursor_style", "terminal.scrollback_preset", "terminal.word_separator", "terminal.theme_dark", "terminal.theme_light", "terminal.color_overrides", "terminal.gpu", "terminal.shell", "terminal.shell_path", "terminal.running", "terminal.powershell_version", "terminal.keep_terminals_running", "terminal.color.foreground", "terminal.color.background", "terminal.color.cursor", "terminal.color.cursorAccent", "terminal.color.selectionBackground", "terminal.color.selectionForeground", "terminal.color.black", "terminal.color.red", "terminal.color.green", "terminal.color.yellow", "terminal.color.blue", "terminal.color.magenta", "terminal.color.cyan", "terminal.color.white", "terminal.color.brightBlack", "terminal.color.brightRed", "terminal.color.brightGreen", "terminal.color.brightYellow", "terminal.color.brightBlue", "terminal.color.brightMagenta", "terminal.color.brightCyan", "terminal.color.brightWhite"],
  "quick-commands": ["quick-search", "quick-filter", "quick-add", "quick-commands-list"],
  "git": ["appearance.gitIgnored", "worktree.prefix", "worktree.refresh", "worktree.root", "worktree.nest", "source_control.group_order", "source_control.compare_base", "source_control.auto_rename_branch", "git-auto-rename-branch-name-template", "source_control.ai_enabled", "source_control.recipes.commit_message.agent", "source_control.recipes.commit_message.args", "source_control.recipes.commit_message.template", "source_control.recipes.branch_name.agent", "source_control.recipes.branch_name.args", "source_control.recipes.branch_name.template"],
  "cleanup": ["cleanup.status", "cleanup.enabled", "cleanup.merged", "cleanup.unchanged", "cleanup.inactive", "cleanup.keep_when", "cleanup.activity"],
  "hosts": ["hosts.auto-reconnect", "hosts.ssh-keys", "hosts.watchdog", "hosts.backups", "hosts.wsl", "hosts.list", "hosts.detect"],
  "session-search": ["usage.session_search", "usage.open_search", "usage.clear_search"],
  "stats": ["usage.claude_enabled", "usage.codex_enabled"],
  "advanced": ["app-data.db", "app-data.backups", "app-data.free", "app-data.compact", "network.proxy_url", "network.proxy_bypass"],
  "about": ["about.version", "about.data", "about.git", "about.claude", "about.codex", "about.webview", "about.privacy", "about.logs", "about.hostDiagnostics", "about.copy"],
  "projects": ["source_control.ledger_model", "projects.name", "projects.color", "projects.prefix", "projects.ticket", "projects.ledger", "projects.path", "projects.template", "projects.icon", "projects.base", "projects.worktreeRoot", "projects.setup", "projects.policy", "projects.wait", "projects.archive", "projects.paths", "projects.trust"],
};

it("registers the same panes, fields, and contributions in the new settings", () => {
  const { panes, contributions } = settingsRegistry;
  expect(panes.map(pane => pane.id)).toEqual(Object.keys(oldEntries));
  expect(Object.fromEntries(panes.map(pane => [pane.id, paneEntries(pane, settingsRegistry).map(entry => entry.id)]))).toEqual(oldEntries);
  expect(contributions.map(({ pane, group, entries }) => [pane, group, entries.map(entry => entry.id)])).toEqual([
    ["git", "settings.g2.branchNames", ["worktree.prefix", "worktree.refresh"]],
    ["git", "settings.g2.worktrees", ["worktree.root", "worktree.nest"]],
    ["git", "settings.g1.sourceControl", ["source_control.group_order", "source_control.compare_base", "source_control.auto_rename_branch", "git-auto-rename-branch-name-template"]],
    ["git", "settings.g1.aiDefaults", ["source_control.ai_enabled", "source_control.recipes.commit_message.agent", "source_control.recipes.commit_message.args", "source_control.recipes.commit_message.template", "source_control.recipes.branch_name.agent", "source_control.recipes.branch_name.args", "source_control.recipes.branch_name.template"]],
  ]);
  expect(Object.keys(import.meta.glob("../features/settings/**/*.ts*"))).toEqual([]);
});

it("translates every registered settings heading and field in both languages", () => {
  const keys = settingsRegistry.panes.flatMap(pane => [pane.titleKey, pane.descKey,
    ...paneEntries(pane, settingsRegistry).flatMap(entry => [entry.titleKey, entry.descKey])]);
  for (const { group } of settingsRegistry.contributions) keys.push(group);
  for (const key of new Set(keys)) {
    if (!key) continue;
    expect(en[key], `English: ${key}`).toBeTruthy();
    expect(vi[key], `Vietnamese: ${key}`).toBeTruthy();
  }
});
