import { useState } from "react";
import { useT } from "../../../../i18n";
import { errorText } from "../../../../ipc/errorText";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Modal } from "../../../../ui/Modal";
import { Switch } from "../../../../ui/Switch";
import { openSessionContentsPalette } from "../../../palette/Palette";
import { Disclosure } from "../../primitives/Disclosure";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import type { SettingsPane } from "../../registry";
import { useSettingsBlock } from "../../useSettingsBlock";

/** S-SE-14: disabling or clearing both persist false; the core removes the index. */
export function SessionSearchPane() {
  const t = useT();
  const [usage, setUsage] = useSettingsBlock("usage");
  const [busy, setBusy] = useState(false), [error, setError] = useState("");
  const [confirm, setConfirm] = useState(false), [cleared, setCleared] = useState(false);
  const save = async (session_search: boolean, clear = false) => {
    setBusy(true); setError(""); setCleared(false);
    try {
      await setUsage({ ...usage, session_search });
      setConfirm(false); setCleared(clear);
    } catch (e) { setError(errorText(e)); } finally { setBusy(false); }
  };
  return <SettingsGroup>
    <SettingsRow id="usage.session_search" label={t("settings.s.searchSwitch")} description={t("settings.s.searchPrivacy")}>
      <Switch id="usage.session_search" checked={usage.session_search} disabled={busy} onCheckedChange={value => void save(value)} />
    </SettingsRow>
    <SettingsRow id="usage.open_search" label={t("settings.s.openPalette")} description={t(usage.session_search ? "settings.s.searchOn" : "settings.s.searchOff")}>
      <button className="btn btn-outline btn-sm" disabled={!usage.session_search || busy} onClick={() => { useUi.getState().closeSettings(); openSessionContentsPalette(); }}><Icon name="search" size={14} />{t("settings.s.openPalette")}</button>
    </SettingsRow>
    <Disclosure title={t("settings.s.advanced")}>
      <SettingsRow id="usage.clear_search" label={t("settings.s.clearData")} description={t("settings.s.clearDescription")}>
        <button className="btn btn-outline btn-sm" disabled={busy} onClick={() => { setError(""); setConfirm(true); }}><Icon name="trash" size={14} />{t("settings.s.clear")}</button>
      </SettingsRow>
    </Disclosure>
    {cleared && <p role="status" className="settings-description">{t("settings.s.cleared")}</p>}
    {!confirm && error && <p role="alert" className="settings-error">{error}</p>}
    {confirm && <Modal size="confirm" role="alertdialog" title={t("settings.s.clearTitle")} description={t("settings.s.clearDescription")} onClose={() => { if (!busy) setConfirm(false); }} footer={<>
      <button className="btn btn-outline" autoFocus disabled={busy} onClick={() => setConfirm(false)}>{t("common.cancel")}</button>
      <button className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void save(false, true)}><Icon name="trash" />{t("settings.s.clear")}</button>
    </>}>{error && <p role="alert" className="settings-error">{error}</p>}</Modal>}
  </SettingsGroup>;
}

export const pane = { id: "session-search", group: "workflows", icon: "search", order: 6, titleKey: "settings.s.search", descKey: "settings.s.searchDescription",
  entries: [
    { id: "usage.session_search", titleKey: "settings.s.searchSwitch", descKey: "settings.s.searchPrivacy", keywords: ["index", "transcript", "tìm kiếm", "hội thoại"] },
    { id: "usage.open_search", titleKey: "settings.s.openPalette", descKey: "settings.s.searchDescription" },
    { id: "usage.clear_search", titleKey: "settings.s.clearData", descKey: "settings.s.clearDescription", keywords: ["clear", "delete", "xoá"] },
  ], Component: SessionSearchPane } satisfies SettingsPane;
