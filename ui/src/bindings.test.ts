import { expect, test } from "vitest";
import type { Settings } from "./bindings/Settings";
import type { SettingsPatch } from "./bindings/SettingsPatch";

test("generated Settings binding matches the Rust shape", () => {
  const s: Settings = {
    default_branch_prefix: "git_username",
    ui_scale: 100,
    language: "vi", theme: "system", keep_awake: "auto", permission_timeout_secs: 600,
    default_agent: "claude", default_mode: "chat", notify_permission: true, notify_turn_done: true,
    claude_path: null, codex_path: null, worktree_root: null,
    sidebar: { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false },
    onboarding_done: false,
    orca_import_enabled: true,
    claude_defaults: { permission_mode: "ask" }, codex_defaults: { permission_mode: "ask" },
    terminal: {}, network: {}, agents_launch: {}, chat: {}, appearance: {}, statusbar: {}, notifications: {}, general: {}, quick_commands: {}, source_control: {}, worktree: {}, cleanup: {}, usage: {}, shortcuts: {},
  };
  expect(s.sidebar.layout).toBe("detailed");
});

test("generated SettingsPatch is a partial update and null clears a path", () => {
  const set: SettingsPatch = { theme: "dark" };
  const clear: SettingsPatch = { claude_path: null };
  expect(JSON.stringify(set)).toBe('{"theme":"dark"}');
  expect(JSON.stringify(clear)).toBe('{"claude_path":null}');
});
