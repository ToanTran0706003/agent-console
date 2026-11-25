import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT, type Key } from "../../i18n";
import { describeError, withErrorTitle, type DescribedError } from "../../ipc/errorText";
import { accountDisplayLabel, statusKey, useAccounts } from "../../state/accounts";
import { useUi } from "../../state/ui";
import { useUsage } from "../../state/usage";
import { useSettings } from "../../state/settings";
import { Menu, type MenuItem } from "../../ui/Menu";
import { ErrorMessage, ErrorState } from "../../ui/ErrorState";
import { Icon } from "../../ui/Icon";
import { chipLevel, resetLine } from "./chips";

const WINDOWS: Record<string, Key> = { five_hour: "status.window.five_hour", seven_day: "status.window.seven_day", seven_day_opus: "status.window.seven_day_opus" };

export function UsagePopover({ provider, anchor, onClose }: { provider: Provider; anchor: HTMLElement; onClose: () => void }) {
  const t = useT();
  const language = useUi(s => s.language);
  const remaining = useSettings(s => s.settings?.statusbar.usage_display === "remaining");
  const byKey = useUsage(s => s.byKey);
  const accounts = useAccounts(s => s.list).filter(a => a.provider === provider);
  const statuses = useAccounts(s => s.status);
  const pending = useAccounts(s => s.pending[provider]);
  const [error, setError] = useState<string | DescribedError>("");
  const [loadError, setLoadError] = useState<DescribedError | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const systemOption = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    let live = true;
    setLoadError(null);
    void useAccounts.getState().load()
      .then(() => live ? useAccounts.getState().checkAccounts(provider) : undefined)
      .catch(e => { if (live) setLoadError(describeError(e)); });
    return () => { live = false; };
  }, [provider, loadAttempt]);
  useLayoutEffect(() => {
    if (loadError !== null && loadAttempt > 0 && document.activeElement === systemOption.current)
      retryButton.current?.focus();
  }, [loadError, loadAttempt]);
  const retryLoad = () => {
    systemOption.current?.focus();
    setLoadError(null);
    setLoadAttempt(n => n + 1);
  };
  const active = accounts.find(a => a.is_default);
  const signedOut = (a: typeof accounts[number]) => provider === "claude" && typeof statuses[statusKey(provider, a.config_dir)] === "object" && (statuses[statusKey(provider, a.config_dir)] as { state: string }).state !== "logged_in";
  const rows = Object.values(byKey).filter(s => s.provider === provider && Number.isFinite(s.used_percent));
  const groups = [...new Set(rows.map(s => s.account_id))].map(id => {
    const account = accounts.find(a => a.id === id);
    const label = account ? accountDisplayLabel(account, accounts) : id === `system:${provider}` ? t("accounts.system") : id;
    const status = account || id === `system:${provider}` ? statuses[statusKey(provider, account?.config_dir ?? null)] : undefined;
    const plan = status && typeof status === "object" ? status.plan : null;
    return { id, label, plan, windows: rows.filter(s => s.account_id === id) };
  });
  const run = async (action: () => Promise<void>) => {
    if (busy || pending) return;
    setBusy(true); setError("");
    try { await action(); }
    catch (e) {
      setError(withErrorTitle(describeError(e), t(`accounts.${provider}.failed`)));
    }
    finally { setBusy(false); }
  };
  const select = (id: string | null) => void run(() => useAccounts.getState().select(provider, id));
  const manage = () => { useAccounts.setState({ targetProvider: provider }); useUi.getState().openSettings("accounts"); };
  const close = () => {
    onClose();
    // Let the outside press focus its target first; restore the chip if focus was otherwise lost.
    window.setTimeout(() => {
      if (anchor.isConnected && document.activeElement === document.body) anchor.focus({ preventScroll: true });
    }, 0);
  };
  const items: MenuItem[] = [
    { kind: "head", label: t(`status.provider.${provider}`) },
    { kind: "custom", node: <div className="usg">
      {rows.length === 0 && <small>{t("accounts.notUpdated")}</small>}
      {groups.map(group => <section className="usage-account" key={group.id}>
        <div className="usage-account-heading"><span className="usage-account-name">{group.label}</span>{group.plan && <span className="badge badge-outline">{group.plan}</span>}</div>
        {group.windows.map(s => {
          const used = Math.max(0, Math.round(s.used_percent));
          const percent = remaining ? 100 - used : used;
          const level = chipLevel(used);
          const windowLabel = WINDOWS[s.window] ? t(WINDOWS[s.window]!) : s.window;
          const reset = resetLine(s.resets_at, new Date(), language);
          return <div className="ur" key={s.window}>
            <span className="usage-window">{windowLabel}</span><span className="usage-percent">{percent}%</span>
            <i className="ub" role="progressbar" aria-label={t("status.p8.windowAria", { account: group.label, window: windowLabel, percent, level: t(`status.p8.level.${level}`) })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.min(100, Math.max(0, percent))}>
              <i className={level} style={{ width: `${Math.min(100, Math.max(0, remaining ? 100 - s.used_percent : s.used_percent))}%` }} />
            </i>
            {reset && <small>{reset}</small>}
          </div>;
        })}
      </section>)}
    </div> },
    { kind: "head", label: t("accounts.accountHeading", { provider: t(`status.provider.${provider}`) }) },
    { kind: "custom", node: <div className="account-switch-list">
      <button ref={systemOption} className="menu-item" type="button" role="menuitemradio" aria-checked={!active} aria-disabled={!active || busy || !!pending} onClick={() => { if (active) select(null); }}><span className="ck">{!active && <Icon name="check" size={15} strokeWidth={1.5} />}</span><span className="menu-label">{t("accounts.system")}</span></button>
      {accounts.filter(a => !signedOut(a)).map(a => <button className="menu-item" key={a.id} type="button" role="menuitemradio" aria-checked={a.is_default} aria-disabled={a.is_default || busy || !!pending} onClick={() => { if (!a.is_default) select(a.id); }}><span className="ck">{a.is_default && <Icon name="check" size={15} strokeWidth={1.5} />}</span><span className="menu-label">{accountDisplayLabel(a, accounts)}</span></button>)}
      {accounts.some(signedOut) && <><h4>{t("accounts.signedOut")}</h4>{accounts.filter(signedOut).map(a => <div key={a.id} className="signed-out-account"><span className="usage-account-name">{a.label}<small>{t("accounts.signInNeeded")}</small></span><button className="btn btn-ghost btn-xs" type="button" role="menuitem" disabled={busy || !!pending} onClick={() => void run(() => useAccounts.getState().login(provider, a.id))}>{t("accounts.signIn")}</button></div>)}</>}
      {pending && <button className="menu-item" type="button" role="menuitem" onClick={() => void useAccounts.getState().cancel(provider).catch(e => setError(describeError(e)))}>{t("common.cancel")}</button>}
      {loadError !== null && <ErrorState title={t("accounts.loadFailed")} error={loadError} onRetry={retryLoad} retryRef={retryButton} />}
      {error && <div role="alert" className="usage-error"><ErrorMessage error={error} /></div>}
    </div> },
    { kind: "sep" },
    { kind: "item", icon: "users", label: t(accounts.length === 0 ? "accounts.addAnother" : "accounts.manage"), onSelect: manage },
  ];
  return <Menu className="usage-popover" label={t("status.usage")} items={items} anchor={anchor} placement="above" onClose={close} />;
}
