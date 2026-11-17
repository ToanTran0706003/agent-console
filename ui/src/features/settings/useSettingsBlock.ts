import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { useApi } from "../../ipc/context";
import { useSettings } from "../../state/settings";
import type { BlockKey, BlockSettings, SettingsBlocks } from "./blocks";

const EMPTY: Record<string, unknown> = {};

/** Blocks are replaced whole: the caller supplies every field it wants to retain. Errors reject to the caller. */
export function useSettingsBlock<K extends BlockKey>(key: K): [SettingsBlocks[K], (next: SettingsBlocks[K]) => Promise<void>] {
  const api = useApi();
  const value = useSettings(s => (s.settings as BlockSettings | null)?.[key]) ?? EMPTY;
  return [value, async next => {
    const settings = await api.settingsSet({ [key]: next } as SettingsPatch);
    useSettings.getState().set(settings);
  }];
}
