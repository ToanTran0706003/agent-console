import { useEffect, useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT, type Key } from "../../i18n";
import { errorText } from "../../ipc/errorText";
import { accountDisplayLabel, statusKey, useAccounts } from "../../state/accounts";
import { useUi } from "../../state/ui";
import { useUsage } from "../../state/usage";
import { Menu, type MenuItem } from "../../ui/Menu";
import { chipLevel, resetLine } from "./chips";

const WINDOWS: Record<string, Key> = { five_hour: "status.window.five_hour", seven_day: "status.window.seven_day", seven_day_opus: "status.window.seven_day_opus" };

export function UsagePopover({ provider, anchor, onClose }: { provider: Provider; anchor: HTMLElement; onClose: () => void }) {
  const t = useT();
  const language = useUi(s => s.language);
  const byKey = useUsage(s => s.byKey);
  const accounts = useAccounts(s => s.list).filter(a => a.provider === provider);
  const statuses = useAccounts(s => s.status);
  const pending = useAccounts(s => s.pending[provider]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void useAccounts.getState().load().then(() => useAccounts.getState().checkAccounts(provider)).catch(() => setError(t("accounts.loadFailed")));
  }, [provider, t]);
  const active = accounts.find(a => a.is_default);
  const signedOut = (a: typeof accounts[number]) => provider === "claude" && typeof statuses[statusKey(provider, a.config_dir)] === "object" && (statuses[statusKey(provider, a.config_dir)] as { state: string }).state !== "logged_in";
  const rows = Object.values(byKey).filter(s => s.provider === provider && Number.isFinite(s.used_percent));
  const run = async (action: () => Promise<void>) => {
    if (busy || pending) return;
    setBusy(true); setError("");
    try { await action(); }
    catch (e) { setError(`${t(`accounts.${provider}.failed`)} ${errorText(e)}`); }
    finally { setBusy(false); }
  };
  const select = (id: string | null) => void run(() => useAccounts.getState().select(provider, id));
  const manage = () => { useAccounts.setState({ targetProvider: provider }); useUi.getState().openSettings("accounts"); };
  const items: MenuItem[] = [
    { kind: "head", label: t(`status.provider.${provider}`) },
    { kind: "custom", node: <div className="provider-identity"><strong>{active ? accountDisplayLabel(active, accounts) : t("accounts.system")}</strong>{rows.length === 0 && <small>{t("accounts.notUpdated")}</small>}
      <div className="usg">{rows.map(s => <div className="ur" key={`${s.account_id}|${s.window}`}>
        <span>{accounts.find(a => a.id === s.account_id)?.label ?? (s.account_id === `system:${provider}` ? t("accounts.system") : s.account_id)} · {WINDOWS[s.window] ? t(WINDOWS[s.window]!) : s.window}</span>
        <b>{Math.max(0, Math.round(s.used_percent))}%</b><i className="ub"><i className={chipLevel(s.used_percent)} style={{ width: `${Math.min(100, Math.max(0, s.used_percent))}%` }} /></i><small>{resetLine(s.resets_at, new Date(), language)}</small>
      </div>)}</div></div> },
    { kind: "head", label: t("accounts.accountHeading", { provider: t(`status.provider.${provider}`) }) },
    { kind: "custom", node: <div className="account-switch-list">
      <button type="button" role="menuitemradio" aria-checked={!active} aria-disabled={!active || busy || !!pending} onClick={() => { if (active) select(null); }}>{!active ? "✓ " : ""}{t("accounts.system")}</button>
      {accounts.filter(a => !signedOut(a)).map(a => <button key={a.id} type="button" role="menuitemradio" aria-checked={a.is_default} aria-disabled={a.is_default || busy || !!pending} onClick={() => { if (!a.is_default) select(a.id); }}>{a.is_default ? "✓ " : ""}{accountDisplayLabel(a, accounts)}</button>)}
      {accounts.some(signedOut) && <><h4>{t("accounts.signedOut")}</h4>{accounts.filter(signedOut).map(a => <div key={a.id} className="signed-out-account"><span>{a.label}<small>{t("accounts.signInNeeded")}</small></span><button type="button" role="menuitem" disabled={busy || !!pending} onClick={() => void run(() => useAccounts.getState().login(provider, a.id))}>{t("accounts.signIn")}</button></div>)}</>}
      {pending && <button type="button" role="menuitem" onClick={() => void useAccounts.getState().cancel(provider).catch(e => setError(errorText(e)))}>{t("common.cancel")}</button>}
      {error && <p role="alert" className="account-error">{error}</p>}
    </div> },
    { kind: "sep" },
    { kind: "item", icon: "users", label: t(accounts.length === 0 ? "accounts.addAnother" : "accounts.manage"), onSelect: manage },
  ];
  return <Menu label={t("status.usage")} items={items} anchor={anchor} placement="above" onClose={onClose} />;
}
