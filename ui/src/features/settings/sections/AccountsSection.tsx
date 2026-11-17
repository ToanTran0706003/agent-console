import { useEffect, useRef, useState } from "react";
import type { Account } from "../../../bindings/Account";
import type { Provider } from "../../../bindings/Provider";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { errorText } from "../../../ipc/errorText";
import { accountDetail, statusKey, useAccounts } from "../../../state/accounts";
import { useUi } from "../../../state/ui";
import { Modal } from "../../../ui/Modal";
import { Icon } from "../../../ui/Icon";
import type { SectionProps } from "../controls";
import "../../accounts/accounts.css";

/** Shared by Settings and the welcome flow: one provider, one selection, one hidden login. */
export function ProviderAccounts({ provider }: { provider: Provider }) {
  const t = useT();
  const api = useApi();
  const list = useAccounts(s => s.list);
  const status = useAccounts(s => s.status);
  const pending = useAccounts(s => s.pending[provider]);
  const health = useAccounts(s => s.health);
  const language = useUi(s => s.language);
  const [removing, setRemoving] = useState<Account | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  useEffect(() => setCopied(false), [pending?.url]);
  const own = list.filter(a => a.provider === provider);
  const active = own.find(a => a.is_default);
  const system = status[statusKey(provider, null)];
  const systemEmail = typeof system === "object" ? system.email : null;
  const systemNeedsSignIn = provider === "codex" && !active && typeof system === "object" && system.state === "logged_out";
  const activeStatus = active ? status[statusKey(provider, active.config_dir)] : undefined;
  const activeNeedsSignIn = provider === "codex" && typeof activeStatus === "object" && activeStatus.state === "logged_out";
  const disabled = busy || !!pending;
  const installed = health === null || health[provider] !== null;
  const name = t(`status.provider.${provider}`);
  const run = async (action: () => Promise<unknown>) => {
    if (disabled) return;
    setBusy(true); setError("");
    try { await action(); }
    catch (e) { setError(`${t(`orca.${provider}.failed`)} ${errorText(e).replace(/^invalid:\s*/i, "")}`); }
    finally { setBusy(false); }
  };
  return <section id={`accounts-${provider}`} aria-label={name} className="provider-group" data-row={`accounts.${provider}`}>
    <header className="provider-heading"><h3><Icon name={provider === "claude" ? "claude" : "codex"} size={16} />{name}</h3>
      <p>{t(`orca.${provider}.optional`)}</p>
      {provider === "codex" && <p>{t("orca.codex.local")}</p>}
    </header>
    <div className="provider-card">
      <div className="provider-setting"><strong>{t(`orca.${provider}.accounts`)}</strong><p>{t(`orca.${provider}.description`)}</p></div>
      {activeNeedsSignIn && <p role="alert" className="account-error">{t("orca.codex.authWarning")}</p>}
      <div className="provider-toolbar"><strong>{t("settings.section.accounts")}</strong><div>
        <button type="button" className="acc-btn sm outline" disabled={disabled || !installed} onClick={() => void run(() => useAccounts.getState().login(provider))}>
          {pending?.accountId === null ? <span className="account-spinner" /> : <Icon name="plus" size={12} />}{t("orca.add")}
        </button>
        {pending && <button type="button" className="acc-btn sm ghost" onClick={() => void useAccounts.getState().cancel(provider).catch(e => setError(errorText(e)))}><Icon name="x" size={12} />{t("common.cancel")}</button>}
      </div></div>
      <p className="provider-caption">{t("orca.showing", { runtime: t("orca.runtime") })}</p>
      {!installed && <p className="account-error" role="alert">{t("onboarding.notInstalled")}</p>}
      {error && <p className="account-error" role="alert">{error}</p>}
      {provider === "codex" && pending?.url && <div className="account-link" role="status">
        <p>{t("orca.codex.linkNotice")}</p>
        <button type="button" className="acc-btn sm ghost" onClick={() => {
          if (!navigator.clipboard) { setError(t("orca.copyFailed")); return; }
          void navigator.clipboard.writeText(pending.url!).then(() => setCopied(true), () => setError(t("orca.copyFailed")));
        }}>{t(copied ? "orca.copied" : "orca.copyLink")}</button>
        <button type="button" className="acc-btn sm ghost" onClick={() => void api.openLoginUrl(pending.url!).catch(e => setError(errorText(e)))}>{t("orca.open")}</button>
      </div>}
      {provider === "codex" && !active && typeof system === "object" && system.state === "logged_out" && <p role="alert" className="account-error">{t("orca.codex.noLogin", { runtime: t("orca.runtime") })}</p>}
      <button type="button" className={`provider-account system ${!active ? "active" : ""} ${systemNeedsSignIn ? "needs-sign-in" : ""}`} disabled={disabled} onClick={() => void run(() => useAccounts.getState().select(provider, null))}>
        <span className="account-main"><span className="account-title">{systemEmail ? t("orca.systemEmail", { email: systemEmail }) : t("orca.system")}{!active && <span className="account-badge">{t("orca.active")}</span>}{systemNeedsSignIn && <span className="account-badge destructive">{t("orca.needsSignIn")}</span>}</span>
          <small>{systemNeedsSignIn ? t("orca.codex.noLogin", { runtime: t("orca.runtime") }) : provider === "codex" && typeof system === "object" && system.method === "api_key" ? t("orca.codex.custom") : t(`orca.${provider}.systemHelp`, { runtime: t("orca.runtime") })}</small></span>
      </button>
      {own.length === 0 && <p className="account-empty">{t(`orca.${provider}.empty`, { runtime: t("orca.runtime") })}</p>}
      {own.map(a => {
        const entry = status[statusKey(provider, a.config_dir)];
        const needsSignIn = typeof entry === "object" && entry.state === "logged_out";
        const needsReauth = provider === "codex" && a.is_default && needsSignIn;
        const reading = !entry || entry === "checking" || entry === "failed" || (typeof entry === "object" && entry.state === "unknown");
        const email = typeof entry === "object" && entry.email ? entry.email : a.label;
        const date = a.last_authenticated_at ? new Date(a.last_authenticated_at).toLocaleString(language, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }) : "";
        const detail = [accountDetail(a, own), needsReauth ? t("orca.codex.outdated") : null, date].filter(Boolean).join(" · ");
        return <div key={a.id} data-testid={`account-${a.id}`} role="group" aria-label={email} className={`provider-account ${a.is_default ? "active" : ""} ${needsReauth ? "needs-sign-in" : ""}`}>
          <button type="button" className="account-select" disabled={disabled || (provider === "claude" && (needsSignIn || reading))} onClick={() => void run(() => useAccounts.getState().select(provider, a.id))}>
            <span className="account-main"><span className="account-title">{email}<span className="account-badge">{t("orca.runtime")}</span>{a.is_default && <span className="account-badge">{t("orca.active")}</span>}{needsReauth && <span className="account-badge destructive">{t("orca.codex.needsReauth")}</span>}</span>
              <small>{provider === "claude" && needsSignIn ? t("orca.signInNeeded") : detail}</small></span>
          </button>
          <div className="account-actions"><button type="button" className="acc-btn sm ghost" disabled={disabled || !installed} onClick={() => void run(() => useAccounts.getState().login(provider, a.id))}>
            {pending?.accountId === a.id ? <span className="account-spinner" /> : <Icon name="refresh" size={12} />}{t(provider === "claude" ? "orca.signInAgain" : "orca.reauthenticate")}
          </button><button type="button" className="acc-btn sm ghost danger" disabled={disabled} onClick={() => setRemoving(a)}><Icon name="trash" size={12} />{t("orca.remove")}</button></div>
        </div>;
      })}
    </div>
    {removing && <Modal title={t(`orca.${provider}.removeTitle`)} width={480} onClose={() => { if (!busy) setRemoving(null); }} footer={<>
      <button type="button" className="acc-btn" disabled={busy} onClick={() => setRemoving(null)}>{t("common.cancel")}</button>
      <button type="button" className="acc-btn danger" disabled={busy} onClick={() => void run(async () => { await useAccounts.getState().remove(removing.id); setRemoving(null); })}>{t("orca.removeAccount")}</button>
    </>}><p className="ob-sub">{t(`orca.${provider}.removeBody`)}</p>{error && <p role="alert" className="account-error">{error}</p>}</Modal>}
  </section>;
}

export function AccountsSection({ visible }: SectionProps & { searching?: boolean }) {
  const api = useApi();
  const t = useT();
  const target = useAccounts(s => s.targetProvider);
  const root = useRef<HTMLDivElement>(null);
  const [loadError, setLoadError] = useState("");
  useEffect(() => {
    const store = useAccounts.getState();
    void store.load().then(() => Promise.all([store.refreshHealth(), store.checkAccounts()])).catch(() => setLoadError(t("orca.loadFailed")));
  }, [api, t]);
  useEffect(() => { if (target) root.current?.querySelector(`#accounts-${target}`)?.scrollIntoView?.({ block: "start" }); }, [target]);
  return <div className="provider-accounts" ref={root}>
    <p className="accounts-intro">{t("orca.optional")}</p>
    {loadError && <p role="alert" className="account-error">{loadError}</p>}
    {(["claude", "codex"] as const).map(provider => visible(`accounts.${provider}`) && <ProviderAccounts key={provider} provider={provider} />)}
    {visible("accounts.setup") && <div className="accounts-setup" data-row="accounts.setup"><button type="button" className="acc-btn sm ghost" onClick={() => useAccounts.getState().openSetup()}>{t("settings.accounts.setup")}</button></div>}
  </div>;
}
