import { useT } from "../../../i18n";
import { Field } from "../Field";
import type { PreferenceProps } from "../controls";

export function NotificationsSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  return <>
    {visible("notify.permission") && <Field id="notify.permission" label={t("settings.notify.permission")} error={errors["notify.permission"]}><input id="notify.permission" type="checkbox" checked={s.notify_permission} onChange={e => void save("notify.permission", { notify_permission: e.target.checked })} /></Field>}
    {visible("notify.done") && <Field id="notify.done" label={t("settings.notify.done")} error={errors["notify.done"]}><input id="notify.done" type="checkbox" checked={s.notify_turn_done} onChange={e => void save("notify.done", { notify_turn_done: e.target.checked })} /></Field>}
    {/* NOTE (17/11): Api.notifyTest is missing (M7-T05); leave the enabled control unwired. */}
    {visible("notify.test") && <Field id="notify.test" label={t("settings.notify.test")}><button id="notify.test" type="button">{t("settings.notify.test")}</button></Field>}
  </>;
}
