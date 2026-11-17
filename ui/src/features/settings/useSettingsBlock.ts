import type { Settings } from "../../bindings/Settings";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { useApi } from "../../ipc/context";
import { useSettings } from "../../state/settings";

type BlockKey = "terminal" | "network" | "agents_launch" | "chat" | "appearance" | "statusbar" | "notifications" | "general" | "quick_commands" | "source_control" | "worktree" | "cleanup" | "usage" | "shortcuts";
const EMPTY: Record<string, never> = {};

/** Blocks are replaced whole: the caller supplies every field it wants to retain. Errors reject to the caller. */
export function useSettingsBlock<K extends BlockKey>(key: K): [Settings[K], (next: Settings[K]) => Promise<void>] {
  const api = useApi();
  const value = useSettings(s => s.settings?.[key]) ?? EMPTY;
  return [value, async next => {
    const settings = await api.settingsSet({ [key]: next } as SettingsPatch);
    useSettings.getState().set(settings);
  }];
}
