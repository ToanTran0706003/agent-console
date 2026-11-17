import { useEffect, useState } from "react";
import type { AppInfo } from "../../../bindings/AppInfo";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { errorText } from "../../../ipc/errorText";
import { Field } from "../Field";
import type { SectionProps } from "../controls";

export function AboutSection({ visible }: SectionProps) {
  const api = useApi();
  const t = useT();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    api.appInfo().then(i => { if (live) setInfo(i); }, e => { if (live) setError(errorText(e)); });
    return () => { live = false; };
  }, [api]);
  return <>
    {error && <p role="alert">{error}</p>}
    {visible("about.version") && <Field id="about.version" label={t("settings.about.version")}><output id="about.version">{t("app.name")} {info?.version}</output></Field>}
    {/* NOTE (17/11): Api.openFolder is missing (M7-T06); leave the enabled control unwired. */}
    {visible("about.data") && <Field id="about.data" label={t("settings.about.data")}><input id="about.data" readOnly value={info?.data_dir ?? ""} /><button type="button">{t("settings.openFolder")}</button></Field>}
  </>;
}
