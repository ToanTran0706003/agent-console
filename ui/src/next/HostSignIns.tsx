import { useState } from "react";
import type { Host } from "../bindings/Host";
import type { HostSignIn } from "../bindings/HostSignIn";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { signInText } from "./accounts/SignIns";

export function HostSignIns({ host, openShell }: { host: Host; openShell: () => void }) {
  const api = useApi();
  const t = useT();
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [rows, setRows] = useState<HostSignIn[]>([]);
  async function check() {
    if (host.kind === "wsl" && !confirm) { setConfirm(true); return; }
    setConfirm(false);
    setBusy(true);
    setFailed(false);
    setRows([]);
    try { setRows(await api.hostSignIns(host.id)); }
    catch { setFailed(true); }
    finally { setBusy(false); }
  }
  return <section className="machine-stack">
    <p>{t("next.scan.own")}</p>
    {confirm && <p>{t("next.scan.wsl")}</p>}
    <div className="machine-row">
      {confirm && <button onClick={() => setConfirm(false)}>{t("sshAdd.cancel")}</button>}
      <button disabled={busy || !host.enabled} aria-busy={busy} onClick={() => void check()}>
        {t(confirm ? "next.scan.start" : busy ? "accounts.status.checking" : "next.scan.check")}
      </button>
      <button disabled={!host.enabled || !host.work_root} onClick={openShell}>{t("next.scan.shell")}</button>
    </div>
    {failed && <p role="alert">{t("next.scan.failed")}</p>}
    {rows.map(row => <div key={row.provider} className="machine-cli">
      <span>{t("next.provider." + row.provider)}</span>
      <span className="machine-name" title={signInText(row)}>{signInText(row)}</span>
      <time dateTime={row.checked_at} title={new Date(row.checked_at).toLocaleString()}>{new Date(row.checked_at).toLocaleTimeString()}</time>
    </div>)}
  </section>;
}
