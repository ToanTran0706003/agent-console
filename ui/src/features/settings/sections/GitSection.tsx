import { useState } from "react";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { errorText } from "../../../ipc/errorText";
import { Field } from "../Field";
import { PrefixControl, TextControl, type PreferenceProps } from "../controls";

export function GitSection({ settings: s, errors, save, visible }: PreferenceProps) {
  const t = useT();
  const api = useApi();
  const [browseError, setBrowseError] = useState("");
  return <>
    {visible("git.prefix") && <PrefixControl id="git.prefix" labelKey="settings.git.prefix" value={s.default_branch_prefix} save={prefix => save("git.prefix", { default_branch_prefix: prefix })} error={errors["git.prefix"]} />}
    {visible("git.root") && <Field id="git.root" label={t("settings.git.root")} error={errors["git.root"] || browseError} description={t("settings.git.rootHelp")}>
      <TextControl id="git.root" value={s.worktree_root ?? ""} save={text => save("git.root", { worktree_root: text.trim() || null })} />
      <button type="button" onClick={async () => { try { const path = await api.pickFolder(); setBrowseError(""); if (path !== null) await save("git.root", { worktree_root: path }); } catch (e) { setBrowseError(errorText(e)); } }}>{t("settings.browse")}</button>
    </Field>}
  </>;
}
