import type { SettingsPane } from "../../../../features/settings/registry";
import { useRef, useState } from "react";
import { useT } from "../../../../i18n";
import type { DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { Switch } from "../../../../ui/Switch";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import { useSettingsWriteError } from "../../saveSettings";
import type { SectionProps } from "../../../../features/settings/controls";

function GitSection({ visible }: SectionProps) {
  const t = useT();
  const writeError = useSettingsWriteError();
  const [appearance, setAppearance] = useSettingsBlock("appearance");
  const [error, setError] = useState<string | DescribedError>("");
  const pending = useRef(Promise.resolve());
  const save = (show_git_ignored: boolean) => {
    pending.current = pending.current.then(async () => {
      try {
        await setAppearance({ ...(useSettings.getState().settings?.appearance ?? appearance), show_git_ignored });
        setError("");
      } catch (error) { setError(writeError(error)); }
    });
  };
  return <SettingsGroup title={t("settings.u.fileExplorer")}>
    {visible("appearance.gitIgnored") && <SettingsRow id="appearance.gitIgnored" label={t("settings.u.gitIgnored")} description={t("settings.u.gitIgnoredDescription")} error={error}>
      <Switch id="appearance.gitIgnored" aria-label={t("settings.u.gitIgnored")} checked={appearance.show_git_ignored} onCheckedChange={save} />
    </SettingsRow>}
  </SettingsGroup>;
}

/** G2 (branch names, worktrees) and G1 (source control) contribute the other Git rows. */
export const pane = {
  id: "git", group: "git", icon: "branch", order: 0,
  titleKey: "settings.section.git", descKey: "settings.pane.git.description",
  entries: [{ id: "appearance.gitIgnored", titleKey: "settings.u.gitIgnored", descKey: "settings.u.gitIgnoredDescription", keywords: ["gitignore", "ignored", "bỏ qua", "tệp"] }],
  Component: GitSection,
} satisfies SettingsPane;
