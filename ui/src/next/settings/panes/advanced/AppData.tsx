import { useContext, useEffect, useState } from "react";
import type { StorageInfo } from "../../../../bindings/StorageInfo";
import { useT } from "../../../../i18n";
import { useUi } from "../../../../state/ui";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { ErrorMessage } from "../../../../ui/ErrorState";
import { formatSize } from "../../../../features/files/tree";
import { Field } from "../../../../features/settings/Field";
import { requireSettingsOnline, SettingsWriteMode, useSettingsWriteError } from "../../saveSettings";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";

/** S-HD-5: what the app's data takes on disk, and giving back the room deleted rows left. */
export function AppData() {
  const api = useApi();
  const t = useT();
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const language = useUi(s => s.language);
  const [info, setInfo] = useState<StorageInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState("");
  const [error, setError] = useState<string | DescribedError>("");
  useEffect(() => {
    let live = true;
    api.storageInfo().then(next => { if (live) setInfo(next); }, e => { if (live) setError(describeError(e)); });
    return () => { live = false; };
  }, [api]);
  const size = (bytes: number | null | undefined) => bytes == null ? t("hd05.unknown") : formatSize(bytes, language);
  async function compact() {
    setBusy(true); setResult(""); setError("");
    try {
      if (nextUi) requireSettingsOnline();
      const done = await api.storageCompact();
      const freed = done.before - done.after;
      setResult(freed > 0 ? t("hd05.freed", { size: size(freed) }) : t("hd05.nothing"));
      setInfo(await api.storageInfo());
    } catch (e) {
      setError(writeError(e));
    } finally {
      setBusy(false);
    }
  }
  return <SettingsGroup title={t("hd05.title")} description={t("hd05.description")}>
    <Field id="app-data.db" label={t("hd05.db")} description={t("hd05.dbDescription")}>
      <output id="app-data.db">{info ? size(info.db_bytes) : ""}</output>
      <button type="button" className="btn btn-outline btn-sm" disabled={!info} onClick={() => info && void api.openFolder(info.folder).catch(e => setError(describeError(e)))}>{t("hd05.openFolder")}</button>
    </Field>
    <Field id="app-data.backups" label={t("hd05.backups")} description={t("hd05.backupsDescription")}>
      <output id="app-data.backups">{info ? size(info.backups_bytes) : ""}</output>
    </Field>
    <Field id="app-data.free" label={t("hd05.free")} description={t("hd05.freeDescription")}>
      <output id="app-data.free">{info ? size(info.free_bytes) : ""}</output>
    </Field>
    <Field id="app-data.compact" label={t("hd05.compact")} description={t("hd05.compactDescription")} error={error || undefined}>
      {result && <output role="status">{result}</output>}
      <button type="button" className="btn btn-outline btn-sm" disabled={busy || !info} aria-busy={busy || undefined} onClick={() => void compact()}>
        {busy ? t("hd05.compacting") : t("hd05.compactButton")}
      </button>
    </Field>
    {error && !info && <div role="alert"><ErrorMessage error={error} /></div>}
  </SettingsGroup>;
}
