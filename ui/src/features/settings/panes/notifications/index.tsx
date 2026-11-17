import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useState } from "react";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { Field } from "../../Field";
import { Switch } from "../../../../ui/Switch";
import type { PreferenceProps } from "../../controls";

/** What the last press of "Send test notification" came to: nothing yet, a toast went out, or Windows refused it. */
type TestResult = { kind: "none" } | { kind: "sent" } | { kind: "refused"; text: string };

export function NotificationsSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  const api = useApi();
  const [result, setResult] = useState<TestResult>({ kind: "none" });
  const sendTest = () => {
    setResult({ kind: "none" });
    api.notifyTest().then(() => setResult({ kind: "sent" }), e => setResult({ kind: "refused", text: errorText(e) }));
  };
  return <>
    {visible("notify.permission") && <Field id="notify.permission" label={t("settings.notify.permission")} error={errors["notify.permission"]}><Switch id="notify.permission" checked={s.notify_permission} onCheckedChange={checked => void save("notify.permission", { notify_permission: checked })} /></Field>}
    {visible("notify.done") && <Field id="notify.done" label={t("settings.notify.done")} error={errors["notify.done"]}><Switch id="notify.done" checked={s.notify_turn_done} onCheckedChange={checked => void save("notify.done", { notify_turn_done: checked })} /></Field>}
    {visible("notify.test") && <Field id="notify.test" label={t("settings.notify.test")} error={result.kind === "refused" ? result.text : undefined}>
      <button id="notify.test" className="btn btn-outline" type="button" onClick={sendTest}>{t("settings.notify.test")}</button>
      {result.kind === "sent" && <p role="status" className="settings-description">{t("settings.notify.sent")}</p>}
    </Field>}
  </>;
}

export const pane = {
  id: "notifications", group: "interface", icon: "activity", order: 3,
  titleKey: "settings.section.notifications", descKey: "settings.pane.notifications.description",
  entries: [
    { id: "notify.permission", titleKey: "settings.notify.permission", keywords: ["notification"] },
    { id: "notify.done", titleKey: "settings.notify.done", keywords: ["notification"] },
    { id: "notify.test", titleKey: "settings.notify.test" },
  ],
  Component: props => <SettingsGroup><NotificationsSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
