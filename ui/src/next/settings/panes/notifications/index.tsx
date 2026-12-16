import { useRef, useState } from "react";
import { requireSettingsOnline, settingsSaveError } from "../../saveSettings";
import type { NotificationsSettings } from "../../../../bindings/NotificationsSettings";
import { APP_NAME } from "../../../../app/constants";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSettings } from "../../../../state/settings";
import { Switch } from "../../../../ui/Switch";
import type { PreferenceProps } from "../../../../features/settings/controls";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";

/** What the last press of "Send test notification" came to: nothing yet, a toast went out, or Windows refused it. */
type TestResult = { kind: "none" } | { kind: "sent" } | { kind: "refused"; text: DescribedError | string };

/** S-SE-9: a master switch over the per-kind toggles; the test button works regardless, to check Windows' side. */
export function NotificationsSection({ settings: s, save, errors, visible, next }: PreferenceProps) {
  const t = useT();
  const api = useApi();
  const block = s.notifications;
  const writes = useRef(Promise.resolve(true));
  const [result, setResult] = useState<TestResult>({ kind: "none" });
  const [testing, setTesting] = useState(false);
  const write = (id: string, patch: Partial<NotificationsSettings>) => {
    writes.current = writes.current.then(() => save(id, { notifications: { ...(useSettings.getState().settings?.notifications ?? block), ...patch } }));
  };
  async function sendTest() {
    if (testing) return;
    setTesting(true);
    setResult({ kind: "none" });
    try {
      if (next) requireSettingsOnline();
      await api.notifyTest();
      setResult({ kind: "sent" });
    } catch (error) {
      setResult({ kind: "refused", text: next ? settingsSaveError(error) : describeError(error) });
    } finally { setTesting(false); }
  }
  const off = !block.enabled;
  return <>
    <SettingsGroup>
      {visible("notify.enabled") && <SettingsRow id="notify.enabled" label={t("settings.n.enabled")} description={t("settings.n.enabledDescription", { app: APP_NAME })} error={errors["notify.enabled"]}>
        <Switch id="notify.enabled" checked={block.enabled} onCheckedChange={enabled => write("notify.enabled", { enabled })} />
      </SettingsRow>}
    </SettingsGroup>
    <SettingsGroup title={t("settings.n.when")}>
      {visible("notify.permission") && <SettingsRow id="notify.permission" label={t("settings.notify.permission")} description={t("settings.n.permissionDescription")} error={errors["notify.permission"]}>
        <Switch id="notify.permission" disabled={off} checked={s.notify_permission} onCheckedChange={checked => void save("notify.permission", { notify_permission: checked })} />
      </SettingsRow>}
      {visible("notify.done") && <SettingsRow id="notify.done" label={t("settings.notify.done")} description={t("settings.n.doneDescription")} error={errors["notify.done"]}>
        <Switch id="notify.done" disabled={off} checked={s.notify_turn_done} onCheckedChange={checked => void save("notify.done", { notify_turn_done: checked })} />
      </SettingsRow>}
      {visible("notify.error") && <SettingsRow id="notify.error" label={t("settings.n.error")} description={t("settings.n.errorDescription")} error={errors["notify.error"]}>
        <Switch id="notify.error" disabled={off} checked={block.session_error} onCheckedChange={session_error => write("notify.error", { session_error })} />
      </SettingsRow>}
      {visible("notify.exited") && <SettingsRow id="notify.exited" label={t("settings.n.exited")} description={t("settings.n.exitedDescription")} error={errors["notify.exited"]}>
        <Switch id="notify.exited" disabled={off} checked={block.session_exited} onCheckedChange={session_exited => write("notify.exited", { session_exited })} />
      </SettingsRow>}
      {visible("notify.focused") && <SettingsRow id="notify.focused" label={t("settings.n.focused")} description={t("settings.n.focusedDescription")} error={errors["notify.focused"]}>
        <Switch id="notify.focused" disabled={off} checked={block.suppress_when_focused} onCheckedChange={suppress_when_focused => write("notify.focused", { suppress_when_focused })} />
      </SettingsRow>}
    </SettingsGroup>
    <SettingsGroup>
      {visible("notify.test") && <SettingsRow id="notify.test" label={t("settings.notify.test")} description={t("settings.n.testDescription")} error={result.kind === "refused" ? result.text : undefined}>
        <button id="notify.test" className="btn btn-outline btn-sm" type="button" disabled={testing} aria-busy={testing} onClick={() => void sendTest()}>{t("settings.notify.test")}</button>
        {result.kind === "sent" && <p role="status" className="settings-description">{t("settings.notify.sent")}</p>}
      </SettingsRow>}
    </SettingsGroup>
  </>;
}

export const pane = {
  id: "notifications", group: "app", icon: "bell", order: 2,
  titleKey: "settings.section.notifications", descKey: "settings.pane.notifications.description",
  entries: [
    { id: "notify.enabled", titleKey: "settings.n.enabled", descKey: "settings.n.enabledDescription", keywords: ["notifications", "toast", "thông báo", "bật tắt"] },
    { id: "notify.permission", titleKey: "settings.notify.permission", descKey: "settings.n.permissionDescription", keywords: ["notification", "permission", "thông báo", "cấp quyền"] },
    { id: "notify.done", titleKey: "settings.notify.done", descKey: "settings.n.doneDescription", keywords: ["notification", "turn done", "thông báo", "xong lượt"] },
    { id: "notify.error", titleKey: "settings.n.error", descKey: "settings.n.errorDescription", keywords: ["notification", "error", "thông báo", "lỗi"] },
    { id: "notify.exited", titleKey: "settings.n.exited", descKey: "settings.n.exitedDescription", keywords: ["notification", "exit", "thông báo", "thoát"] },
    { id: "notify.focused", titleKey: "settings.n.focused", descKey: "settings.n.focusedDescription", keywords: ["focused", "quiet", "đang xem", "im lặng"] },
    { id: "notify.test", titleKey: "settings.notify.test", descKey: "settings.n.testDescription", keywords: ["test", "toast", "thử"] },
  ],
  Component: NotificationsSection,
} satisfies SettingsPane;
