import { CopyErrorDetails, ErrorDetails, ErrorMessage } from "../../../../ui/ErrorState";
import { useContext, useEffect, useMemo, useState } from "react";
import type { SessionSearchStatus } from "../../../../bindings/SessionSearchStatus";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Modal } from "../../../../ui/Modal";
import { Switch } from "../../../../ui/Switch";
import { Disclosure } from "../../../../features/settings/primitives/Disclosure";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";
import { requireSettingsOnline, SettingsWriteMode, useSettingsWriteError } from "../../saveSettings";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";

/** S-SE-14: disabling or clearing both persist false; the core removes the index. */
export function SessionSearchPane() {
  const t = useT(), api = useApi();
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const [usage, setUsage] = useSettingsBlock("usage");
  const [status, setStatus] = useState<SessionSearchStatus>();
  const [statusError, setStatusError] = useState<DescribedError | null>(null);
  useEffect(() => {
    setStatus(undefined); setStatusError(null);
    if (!usage.session_search) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    let pollDelay = 2000, retryDelay = 2000;
    const check = async () => {
      let delay;
      try {
        const next = await api.sessionSearchStatus();
        if (!active) return;
        setStatus(next); setStatusError(null);
        pollDelay = next.backfill_complete ? 10000 : 2000;
        retryDelay = 2000;
        delay = pollDelay;
      } catch (e) {
        if (!active) return;
        setStatusError(describeError(e));
        delay = Math.max(pollDelay, retryDelay);
        retryDelay = Math.min(retryDelay * 2, 30000);
      }
      timer = setTimeout(() => void check(), delay);
    };
    void check();
    return () => { active = false; clearTimeout(timer); };
  }, [api, usage.session_search]);
  const [busy, setBusy] = useState(false), [error, setError] = useState<string | DescribedError | null>(null);
  const [confirm, setConfirm] = useState(false), [cleared, setCleared] = useState(false);
  const statusText = !usage.session_search ? t("settings.s.searchOff") : statusError ? t("settings.s.searchStatusError", { error: statusError.title }) : !status ? t("settings.s.searchChecking") : !status.enabled ? t("settings.s.searchOff") : t(status.backfill_complete ? "settings.s.searchComplete" : "settings.s.searchIndexing", { count: status.searchable_sessions });
  const showStatusError = usage.session_search && !!statusError;
  const statusHint = useMemo(() => <span role="status">{showStatusError && <Icon name="alert" size={12} />}{statusText}</span>, [showStatusError, statusText]);
  const save = async (session_search: boolean, clear = false) => {
    setBusy(true); setError(null); setCleared(false);
    try {
      if (nextUi) requireSettingsOnline();
      await setUsage({ ...usage, session_search });
      setConfirm(false); setCleared(clear);
    } catch (e) { setError(writeError(e)); } finally { setBusy(false); }
  };
  return <SettingsGroup>
    <SettingsRow id="usage.session_search" label={t("settings.s.searchSwitch")} description={t("settings.s.searchPrivacy")} hint={statusHint}>
      <Switch id="usage.session_search" checked={usage.session_search} disabled={busy} onCheckedChange={value => void save(value)} />
    </SettingsRow>
    {showStatusError && statusError && <><ErrorDetails detail={statusError.detail} /><CopyErrorDetails error={{ ...statusError, title: statusText }} /></>}
    <SettingsRow id="usage.open_search" label={t("settings.s.openPalette")} description={t(usage.session_search ? "settings.look18.openPaletteOn" : "settings.look18.openPaletteOff")}>
      <button className="btn btn-outline btn-sm" disabled={!usage.session_search || busy} onClick={() => { useUi.getState().closeSettings(); useUi.getState().setPaletteOpen(true, "contents"); }}><Icon name="search" size={14} />{t("settings.s.openPalette")}</button>
    </SettingsRow>
    <Disclosure title={t("settings.s.advanced")}>
      <SettingsRow id="usage.clear_search" label={t("settings.s.clearData")} description={t("settings.s.clearDescription")}>
        <button className="btn btn-outline btn-sm" disabled={busy} onClick={() => { setError(null); setConfirm(true); }}><Icon name="trash" size={14} />{t("settings.s.clear")}</button>
      </SettingsRow>
    </Disclosure>
    {cleared && <p role="status" className="settings-description">{t("settings.s.cleared")}</p>}
    {!confirm && error && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}
    {confirm && <Modal size="confirm" role="alertdialog" title={t("settings.s.clearTitle")} description={t("settings.s.clearDescription")} onClose={() => { if (!busy) setConfirm(false); }} footer={<>
      <button className="btn btn-outline" autoFocus disabled={busy} onClick={() => setConfirm(false)}>{t("common.cancel")}</button>
      <button className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void save(false, true)}><Icon name="trash" />{t("settings.s.clear")}</button>
    </>}>{error && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}</Modal>}
  </SettingsGroup>;
}

export const pane = { id: "session-search", group: "machines", icon: "search", order: 1, titleKey: "settings.look14.history", descKey: "settings.s.searchDescription",
  entries: [
    { id: "usage.session_search", titleKey: "settings.s.searchSwitch", descKey: "settings.s.searchPrivacy", keywords: ["index", "transcript", "tìm kiếm", "hội thoại"] },
    { id: "usage.open_search", titleKey: "settings.s.openPalette", descKey: "settings.s.searchDescription" },
    { id: "usage.clear_search", titleKey: "settings.s.clearData", descKey: "settings.s.clearDescription", keywords: ["clear", "delete", "xoá"] },
  ], Component: SessionSearchPane } satisfies SettingsPane;
