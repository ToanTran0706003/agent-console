import type { SettingsPane } from "../../registry";
import { useEffect, useRef, useState } from "react";
import type { Account } from "../../../../bindings/Account";
import type { Provider } from "../../../../bindings/Provider";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { accountDetail, statusKey, useAccounts } from "../../../../state/accounts";
import { useUi } from "../../../../state/ui";
import { useSettings } from "../../../../state/settings";
import { Modal } from "../../../../ui/Modal";
import { Icon } from "../../../../ui/Icon";
import type { SectionProps } from "../../controls";
import "../../../accounts/accounts.css";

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
    catch (e) { setError(`${t(`accounts.${provider}.failed`)} ${errorText(e).replace(/^invalid:\s*/i, "")}`); }
    finally { setBusy(false); }
  };
  return <section id={`accounts-${provider}`} aria-label={name} className="provider-group" data-row={`accounts.${provider}`} data-settings-section={`accounts.${provider}`} data-settings-search-title={t(`accounts.${provider}.accounts`)}>
    <header className="provider-heading"><h3><Icon name={provider === "claude" ? "claude" : "codex"} size={16} />{name}</h3>
      <p>{t(`accounts.${provider}.optional`)}</p>
      {provider === "codex" && <p>{t("accounts.codex.local")}</p>}
    </header>
    <div className="provider-card">
      <div className="provider-setting"><strong>{t(`accounts.${provider}.accounts`)}</strong><p>{t(`accounts.${provider}.description`)}</p></div>
      {activeNeedsSignIn && <p role="alert" className="account-error">{t("accounts.codex.authWarning")}</p>}
      <div className="provider-toolbar"><strong>{t("settings.section.accounts")}</strong><div>
        <button type="button" className="btn btn-outline btn-sm" disabled={disabled || !installed} onClick={() => void run(() => useAccounts.getState().login(provider))}>
          {pending?.accountId === null ? <span className="account-spinner" /> : <Icon name="plus" size={12} />}{t("accounts.add")}
        </button>
        {pending && <button type="button" className="btn btn-ghost btn-sm" onClick={() => void useAccounts.getState().cancel(provider).catch(e => setError(errorText(e)))}><Icon name="x" size={12} />{t("common.cancel")}</button>}
      </div></div>
      <p className="provider-caption">{t("accounts.showing", { runtime: t("accounts.runtime") })}</p>
      {!installed && <p className="account-error" role="alert">{t("onboarding.notInstalled")}</p>}
      {error && <p className="account-error" role="alert">{error}</p>}
      {provider === "codex" && pending?.url && <div className="account-link" role="status">
        <p>{t("accounts.codex.linkNotice")}</p>
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => {
          if (!navigator.clipboard) { setError(t("accounts.copyFailed")); return; }
          void navigator.clipboard.writeText(pending.url!).then(() => setCopied(true), () => setError(t("accounts.copyFailed")));
        }}>{t(copied ? "accounts.copied" : "accounts.copyLink")}</button>
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => void api.openLoginUrl(pending.url!).catch(e => setError(errorText(e)))}>{t("accounts.open")}</button>
      </div>}
      {provider === "codex" && !active && typeof system === "object" && system.state === "logged_out" && <p role="alert" className="account-error">{t("accounts.codex.noLogin", { runtime: t("accounts.runtime") })}</p>}
      <button type="button" className={`provider-account system ${!active ? "active" : ""} ${systemNeedsSignIn ? "needs-sign-in" : ""}`} disabled={disabled} onClick={() => void run(() => useAccounts.getState().select(provider, null))}>
        <span className="account-main"><span className="account-title">{systemEmail ? t("accounts.systemEmail", { email: systemEmail }) : t("accounts.system")}{!active && <span className="account-badge">{t("accounts.active")}</span>}{systemNeedsSignIn && <span className="account-badge destructive">{t("accounts.needsSignIn")}</span>}</span>
          <small>{systemNeedsSignIn ? t("accounts.codex.noLogin", { runtime: t("accounts.runtime") }) : provider === "codex" && typeof system === "object" && system.method === "api_key" ? t("accounts.codex.custom") : t(`accounts.${provider}.systemHelp`, { runtime: t("accounts.runtime") })}</small></span>
      </button>
      {own.length === 0 && <p className="account-empty">{t(`accounts.${provider}.empty`, { runtime: t("accounts.runtime") })}</p>}
      {own.map(a => {
        const entry = status[statusKey(provider, a.config_dir)];
        const needsSignIn = typeof entry === "object" && entry.state === "logged_out";
        const needsReauth = provider === "codex" && a.is_default && needsSignIn;
        const reading = !entry || entry === "checking" || entry === "failed" || (typeof entry === "object" && entry.state === "unknown");
        const email = typeof entry === "object" && entry.email ? entry.email : a.label;
        const date = a.last_authenticated_at ? new Date(a.last_authenticated_at).toLocaleString(language, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }) : "";
        const detail = [accountDetail(a, own), needsReauth ? t("accounts.codex.outdated") : null, date].filter(Boolean).join(" · ");
        return <div key={a.id} data-testid={`account-${a.id}`} role="group" aria-label={email} className={`provider-account ${a.is_default ? "active" : ""} ${needsReauth ? "needs-sign-in" : ""}`}>
          <button type="button" className="account-select" disabled={disabled || (provider === "claude" && (needsSignIn || reading))} onClick={() => void run(() => useAccounts.getState().select(provider, a.id))}>
            <span className="account-main"><span className="account-title">{email}<span className="account-badge">{t("accounts.runtime")}</span>{a.source === "orca" && <span className="account-badge">{t("accounts.import.badge")}</span>}{a.is_default && <span className="account-badge">{t("accounts.active")}</span>}{needsReauth && <span className="account-badge destructive">{t("accounts.codex.needsReauth")}</span>}</span>
              <small>{provider === "claude" && needsSignIn ? t("accounts.signInNeeded") : detail}</small></span>
          </button>
          <div className="account-actions"><button type="button" className="btn btn-ghost btn-sm" disabled={disabled || !installed} onClick={() => void run(() => useAccounts.getState().login(provider, a.id))}>
            {pending?.accountId === a.id ? <span className="account-spinner" /> : <Icon name="refresh" size={12} />}{t(provider === "claude" ? "accounts.signInAgain" : "accounts.reauthenticate")}
          </button><button type="button" className="btn btn-ghost btn-sm" disabled={disabled} onClick={() => setRemoving(a)}><Icon name="trash" size={12} />{t("accounts.remove")}</button></div>
        </div>;
      })}
    </div>
    {removing && <Modal title={t(`accounts.${provider}.removeTitle`)} width={480} onClose={() => { if (!busy) setRemoving(null); }} footer={<>
      <button type="button" className="btn btn-outline" disabled={busy} onClick={() => setRemoving(null)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} onClick={() => void run(async () => { await useAccounts.getState().remove(removing.id); setRemoving(null); })}>{t("accounts.removeAccount")}</button>
    </>}><p className="ob-sub">{t(removing.source === "orca" ? "accounts.import.removeBody" : `accounts.${provider}.removeBody`)}</p>{error && <p role="alert" className="account-error">{error}</p>}</Modal>}
  </section>;
}

export function AccountsSection({ visible }: SectionProps & { searching?: boolean }) {
  const api = useApi();
  const t = useT();
  const target = useAccounts(s => s.targetProvider);
  const imported = useAccounts(s => s.orcaImport);
  const enabled = useSettings(s => s.settings?.orca_import_enabled) ?? true;
  const [syncing, setSyncing] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const [loadError, setLoadError] = useState("");
  useEffect(() => {
    const store = useAccounts.getState();
    void store.syncOrca().then(() => Promise.all([store.refreshHealth(), store.checkAccounts()])).catch(() => setLoadError(t("accounts.loadFailed")));
  }, [api, t]);
  useEffect(() => { if (target) root.current?.querySelector(`#accounts-${target}`)?.scrollIntoView?.({ block: "start" }); }, [target]);
  return <div className="provider-accounts" ref={root}>
    <p className="accounts-intro">{t("accounts.optional")}</p>
    {imported?.detected && visible("accounts.import") && <div className="provider-setting" data-row="accounts.import" data-settings-section="accounts.import" data-settings-search-title={t("accounts.import.label")}>
      <label><input type="checkbox" role="switch" checked={enabled} disabled={syncing} onChange={e => {
        const next = e.target.checked;
        setSyncing(true); setLoadError("");
        void api.settingsSet({ orca_import_enabled: next }).then(async settings => {
          useSettings.getState().set(settings);
          await useAccounts.getState().syncOrca();
          await useAccounts.getState().checkAccounts();
        }).catch(e => setLoadError(errorText(e))).finally(() => setSyncing(false));
      }} />{t("accounts.import.label")}</label>
      <p>{t("accounts.import.description", { claude: imported.claude, codex: imported.codex })}</p>
    </div>}
    {loadError && <p role="alert" className="account-error">{loadError}</p>}
    {(["claude", "codex"] as const).map(provider => visible(`accounts.${provider}`) && <ProviderAccounts key={provider} provider={provider} />)}
    {visible("accounts.setup") && <div className="accounts-setup" data-row="accounts.setup" data-settings-section="accounts.setup" data-settings-search-title={t("settings.accounts.setup")}><button type="button" className="btn btn-ghost btn-sm" onClick={() => useAccounts.getState().openSetup()}>{t("settings.accounts.setup")}</button></div>}
  </div>;
}

export const pane = {
  id: "accounts", group: "capabilities", icon: "users", order: 1,
  titleKey: "settings.section.accounts", descKey: "settings.pane.accounts.description",
  entries: [
    { id: "accounts.import", titleKey: "accounts.import.label", keywords: ["import", "login"] },
    { id: "accounts.claude", titleKey: "accounts.claude.accounts", keywords: ["login", "sign in", "default", "remove", "provider"] },
    { id: "accounts.codex", titleKey: "accounts.codex.accounts", keywords: ["login", "sign in", "default", "remove", "provider"] },
    { id: "accounts.setup", titleKey: "settings.accounts.setup", keywords: ["welcome", "first run", "onboarding", "install", "tools"] },
  ],
  Component: AccountsSection,
} satisfies SettingsPane;
