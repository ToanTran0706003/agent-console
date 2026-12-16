import { useContext } from "react";
import type { Settings } from "../../bindings/Settings";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { useApi } from "../../ipc/context";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useSettings } from "../../state/settings";
import { SettingsWriteMode, saveSettings } from "../../next/settings/saveSettings";

type BlockKey = keyof typeof SETTINGS_BLOCK_DEFAULTS;

/** Blocks are replaced whole: the caller supplies every field it wants to retain. Errors reject to the caller. */
export function useSettingsBlock<K extends BlockKey>(key: K): [Settings[K], (next: Settings[K]) => Promise<void>] {
  const api = useApi();
  const nextUi = useContext(SettingsWriteMode);
  // before settings load: the Rust defaults, so a pane never renders a half-empty block
  const value = useSettings(s => s.settings?.[key]) ?? (SETTINGS_BLOCK_DEFAULTS[key] as Settings[K]);
  return [value, async next => {
    const patch = { [key]: next } as SettingsPatch;
    if (nextUi) await saveSettings(api, patch);
    else useSettings.getState().set(await api.settingsSet(patch));
  }];
}
