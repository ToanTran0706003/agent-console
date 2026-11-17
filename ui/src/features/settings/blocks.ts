// W0: replaced by ui/src/bindings/<Block>Settings.ts when rust/settings-w0 lands
import type { Settings } from "../../bindings/Settings";
import type { SettingsPatch } from "../../bindings/SettingsPatch";

export type SettingsBlocks = {
  terminal: Record<string, unknown>;
  network: Record<string, unknown>;
  agents_launch: Record<string, unknown>;
  chat: Record<string, unknown>;
  appearance: Record<string, unknown>;
  statusbar: Record<string, unknown>;
  notifications: Record<string, unknown>;
  general: Record<string, unknown>;
  quick_commands: Record<string, unknown>;
  source_control: Record<string, unknown>;
  worktree: Record<string, unknown>;
  cleanup: Record<string, unknown>;
  usage: Record<string, unknown>;
  shortcuts: Record<string, unknown>;
};
export type BlockKey = keyof SettingsBlocks;
export type BlockSettings = Settings & SettingsBlocks;
export type BlockPatch = SettingsPatch & Partial<SettingsBlocks>;

export function emptySettingsBlocks(): SettingsBlocks {
  return { terminal: {}, network: {}, agents_launch: {}, chat: {}, appearance: {}, statusbar: {}, notifications: {}, general: {}, quick_commands: {}, source_control: {}, worktree: {}, cleanup: {}, usage: {}, shortcuts: {} };
}
