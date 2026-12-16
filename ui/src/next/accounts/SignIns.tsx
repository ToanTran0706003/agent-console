import { useEffect, useState } from "react";
import type { HostSignIn } from "../../bindings/HostSignIn";
import type { ScannedSignIn } from "../../bindings/ScannedSignIn";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { statusKey, useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";

export function signInText(row: ScannedSignIn | HostSignIn) {
  const { problem, status } = row;
  if (problem === "missing_cli" && "checked_at" in row) return t("next.scan.loginPath");
  if (problem) return t("next.scan." + problem);
  if (status.state !== "logged_in") return t(status.state === "logged_out" ? "accounts.signedOut" : "next.scan.failed");
  return [status.email || t("accounts.status.loggedIn"), status.organization].filter(Boolean).join(" · ");
}

export function SignIns() {
  const t = useT();
  const api = useApi();
  const accounts = useAccounts(s => s.list);
  const enabled = useSettings(s => s.settings?.orca_import_enabled);
  const [rows, setRows] = useState<ScannedSignIn[]>([]);
  const [attempt, retry] = useState(0);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let live = true;
    setRows([]);
    setLoading(true);
    setFailed(false);
    void api.accountsScan(row => {
      if (live) setRows(old => old.concat(row));
    }).then(result => {
      if (!live) return;
      setRows(result);
      for (const row of result) if (row.source === "system_default") {
        useAccounts.setState(s => ({ status: Object.assign({}, s.status, { [statusKey(row.provider, null)]: row.status }) }));
      }
    }, () => { if (live) setFailed(true); }).finally(() => { if (live) setLoading(false); live = false; });
    return () => { live = false; };
  }, [api, attempt, enabled]);

  async function choose(row: ScannedSignIn) {
    setBusy(true);
    setFailed(false);
    try {
      const store = useAccounts.getState();
      if (row.source === "orca" && row.reference) store.set(await api.accountUseScanned(row.provider, row.reference));
      else await store.select(row.provider, null);
    } catch { setFailed(true); }
    finally { setBusy(false); }
  }
  return <section aria-label={t("next.scan.title")} aria-busy={loading || busy}>
    <div className="account-line"><strong>{t("next.scan.title")}</strong>
      <button disabled={loading || busy} onClick={() => retry(n => n + 1)}>{t("next.scan.rescan")}</button>
    </div>
    {failed && <p role="alert">{t("next.scan.failed")}</p>}
    {(["claude", "codex"] as const).map(provider => {
      const found = rows.filter(row => row.provider === provider);
      return <div key={provider}>
        {loading && !found.some(r => r.source === "system_default") && <p role="status">{t("next.provider." + provider)} · {t("accounts.status.checking")}</p>}
        {found.map(row => {
          const env = row.source === "environment";
          const linked = row.source === "orca";
          const added = linked ? row.added || accounts.some(a => a.provider === provider && a.external_id === row.reference)
            : !accounts.some(a => a.provider === provider && a.is_default);
          const title = t("next.provider." + provider) + " · " + (env ? row.reference : signInText(row));
          const detail = linked ? t("accounts.import.badge") : env ? t("next.scan.env")
            : [row.reference || t("next.scan.folder"), row.folder].filter(Boolean).join(" · ");
          return <div className="account-line" key={row.source + row.reference}>
            <div className="account-name"><div title={title}>{title}</div><small title={detail}>{detail}</small></div>
            {!env && row.status.state === "logged_in" && (added ? <span className="account-active">{t("next.scan.added")}</span>
              : <button disabled={busy} onClick={() => void choose(row)}>{t("next.scan.use")}</button>)}
          </div>;
        })}
      </div>;
    })}
    {!loading && !failed && rows.every(r => r.status.state === "logged_out" && !r.problem) && <p>{t("next.scan.empty")}</p>}
  </section>;
}
