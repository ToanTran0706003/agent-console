import { createContext, useContext } from "react";
import type { Settings } from "../../bindings/Settings";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { t } from "../../i18n";
import type { Api } from "../../ipc/api";
import { describeError, withErrorTitle } from "../../ipc/errorText";
import { useSettings } from "../../state/settings";

export const SettingsWriteMode = createContext(false);

class SettingsOffline extends Error {}

export function requireSettingsOnline() {
  if (!navigator.onLine) throw new SettingsOffline();
}

export function settingsSaveError(error: unknown) {
  return error instanceof SettingsOffline ? t("next.settings.offline") : withErrorTitle(describeError(error), t("next.settings.saveFailed"));
}

export function useSettingsWriteError() {
  return useContext(SettingsWriteMode) ? settingsSaveError : describeError;
}

export async function saveSettings(api: Api, proposed: SettingsPatch) {
  const current = useSettings.getState().settings;
  const patch = Object.fromEntries(Object.entries(proposed).filter(([key, value]) =>
    value !== undefined && JSON.stringify(value) !== JSON.stringify(current?.[key as keyof Settings]),
  ));
  if (!Object.keys(patch).length) return;
  requireSettingsOnline();
  useSettings.getState().set(await api.settingsSet(patch));
}
