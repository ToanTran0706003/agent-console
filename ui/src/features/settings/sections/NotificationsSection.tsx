import { useState } from "react";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { errorText } from "../../../ipc/errorText";
import { Field } from "../Field";
import type { PreferenceProps } from "../controls";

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
    {visible("notify.permission") && <Field id="notify.permission" label={t("settings.notify.permission")} error={errors["notify.permission"]}><input id="notify.permission" type="checkbox" checked={s.notify_permission} onChange={e => void save("notify.permission", { notify_permission: e.target.checked })} /></Field>}
    {visible("notify.done") && <Field id="notify.done" label={t("settings.notify.done")} error={errors["notify.done"]}><input id="notify.done" type="checkbox" checked={s.notify_turn_done} onChange={e => void save("notify.done", { notify_turn_done: e.target.checked })} /></Field>}
    {visible("notify.test") && <Field id="notify.test" label={t("settings.notify.test")} error={result.kind === "refused" ? result.text : undefined}>
      <button id="notify.test" type="button" onClick={sendTest}>{t("settings.notify.test")}</button>
      {result.kind === "sent" && <p role="status" className="settings-description">{t("settings.notify.sent")}</p>}
    </Field>}
  </>;
}
