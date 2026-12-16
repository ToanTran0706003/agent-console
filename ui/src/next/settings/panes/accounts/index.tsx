import { ErrorMessage } from "../../../../ui/ErrorState";
import type { SettingsPane } from "../../../../features/settings/registry";
import { useContext, useEffect, useId, useRef, useState } from "react";
import type { Account } from "../../../../bindings/Account";
import type { Provider } from "../../../../bindings/Provider";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, withErrorTitle, type DescribedError } from "../../../../ipc/errorText";
import { accountDetail, statusKey, useAccounts } from "../../../../state/accounts";
import { useUi } from "../../../../state/ui";
import { useSettings } from "../../../../state/settings";
import { Modal } from "../../../../ui/Modal";
import { Icon } from "../../../../ui/Icon";
import { Tooltip } from "../../../../ui/Tooltip";
import { Switch } from "../../../../ui/Switch";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { SettingsWriteMode, saveSettings, useSettingsWriteError } from "../../saveSettings";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import type { RunningSwitch } from "../../../../bindings/RunningSwitch";
import { scrollWithin } from "../../../../features/settings/scrollWithin";
import type { SectionProps } from "../../../../features/settings/controls";
import "../../../../features/accounts/accounts.css";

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
  const [error, setError] = useState<string | DescribedError>("");
  const [copied, setCopied] = useState(false);
  useEffect(() => setCopied(false), [pending?.url]);
  // S-AC-17: Claude auth variables in the app's own environment, by name; System default uses them, managed accounts do not
  const [envWarning, setEnvWarning] = useState<string[]>([]);
  useEffect(() => {
    if (provider !== "claude") return;
    let live = true;
    void api.accountsEnvWarning().then(names => { if (live) setEnvWarning(names); }, () => {});
    return () => { live = false; };
  }, [api, provider]);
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
    catch (e) {
      setError(withErrorTitle(describeError(e), t(`accounts.${provider}.failed`)));
    }
    finally { setBusy(false); }
  };
  const systemLabel = systemEmail ? t("accounts.systemEmail", { email: systemEmail }) : t("accounts.system");
  const systemHelp = systemNeedsSignIn ? t("accounts.codex.noLogin", { runtime: t("accounts.runtime") }) : provider === "codex" && typeof system === "object" && system.method === "api_key" ? t("accounts.codex.custom") : t(`accounts.${provider}.systemHelp`, { runtime: t("accounts.runtime") });
  // P9b: one settings group per provider; rows are flat inside its card (no pills), state is a .badge, actions are icon buttons
  return <section id={`accounts-${provider}`} aria-label={name} className="provider-accounts-group" data-row={`accounts.${provider}`} data-settings-section={`accounts.${provider}`} data-settings-search-title={t(`accounts.${provider}.accounts`)}>
    <SettingsGroup title={name} description={t(`accounts.${provider}.optional`)} action={<div className="account-actions">
      {pending && <button type="button" className="btn btn-ghost btn-sm" onClick={() => void useAccounts.getState().cancel(provider).catch(e => setError(describeError(e)))}>{t("common.cancel")}</button>}
      <button type="button" className="btn btn-outline btn-sm" disabled={disabled || !installed} onClick={() => void run(() => useAccounts.getState().login(provider))}>
        {pending?.accountId === null ? <span className="account-spinner" /> : <Icon name="plus" size={16} />}{t("accounts.add")}
      </button>
    </div>}>
      {activeNeedsSignIn && <p role="alert" className="account-error">{t("accounts.codex.authWarning")}</p>}
      {envWarning.map(name => <p key={name} role="alert" className="account-error">{t("accounts.claude.envWarning", { name })}</p>)}
      {!installed && <p className="account-error" role="alert">{t("onboarding.notInstalled")}</p>}
      {error && <div className="account-error" role="alert"><ErrorMessage error={error} /></div>}
      {/* S-AC-7: each CLI's link as soon as it prints it; Claude also takes the code its page shows */}
      {pending?.url && <div className="account-link">
        <p role="status">{t(`accounts.${provider}.linkNotice`)}</p>
        <div className="account-link-row">
          <span className="account-link-url" translate="no">{pending.url}</span>
          <button type="button" className="btn btn-outline btn-xs" onClick={() => {
            if (!navigator.clipboard) { setError(t("accounts.copyFailed")); return; }
            void navigator.clipboard.writeText(pending.url!).then(() => setCopied(true), () => setError(t("accounts.copyFailed")));
          }}><Icon name={copied ? "check" : "copy"} size={12} />{t(copied ? "accounts.copied" : "accounts.copyLink")}</button>
          <button type="button" className="btn btn-ghost btn-xs" onClick={() => void api.openLoginUrl(pending.url!).catch(e => setError(describeError(e)))}><Icon name="external-link" size={12} />{t("accounts.open")}</button>
        </div>
        {provider === "claude" && <PasteCode key={pending.requestId} provider={provider} />}
      </div>}
      <div className="settings-field account-row" data-active={!active || undefined}>
        <button type="button" className="account-select" disabled={disabled} onClick={() => void run(() => useAccounts.getState().select(provider, null))}>
          <span className="account-title">{systemLabel}</span><span className="settings-description">{systemHelp}</span>
        </button>
        <div className="account-actions">
          {systemNeedsSignIn && <span className="badge badge-destructive">{t("accounts.needsSignIn")}</span>}
          {!active && <span className="badge badge-outline">{t("accounts.active")}</span>}
        </div>
      </div>
      {own.map(a => {
        const entry = status[statusKey(provider, a.config_dir)];
        const needsSignIn = typeof entry === "object" && entry.state === "logged_out";
        const needsReauth = provider === "codex" && a.is_default && needsSignIn;
        const reading = !entry || entry === "checking" || entry === "failed" || (typeof entry === "object" && entry.state === "unknown");
        const email = typeof entry === "object" && entry.email ? entry.email : a.label;
        const date = a.last_authenticated_at ? new Date(a.last_authenticated_at).toLocaleString(language, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }) : "";
        const detail = [accountDetail(a, own), needsReauth ? t("accounts.codex.outdated") : null, date].filter(Boolean).join(" · ");
        const again = t(provider === "claude" ? "accounts.signInAgain" : "accounts.reauthenticate");
        return <div key={a.id} data-testid={`account-${a.id}`} role="group" aria-label={email} className="settings-field account-row" data-active={a.is_default || undefined}>
          {/* S-AC-17: the core refuses a signed-out account of either provider */}
          <button type="button" className="account-select" disabled={disabled || needsSignIn || (provider === "claude" && reading)} onClick={() => void run(() => useAccounts.getState().select(provider, a.id))}>
            <span className="account-title">{email}</span><span className="settings-description">{needsSignIn && !needsReauth ? t("accounts.signInNeeded") : detail}</span>
          </button>
          <div className="account-actions">
            {/* a status beside real buttons: plain muted text with a glyph, never a filled chip (M20-T18) */}
            {a.source === "orca" && <span className="badge account-linked"><Icon name="link" size={12} />{t("accounts.import.badge")}</span>}
            {needsReauth && <span className="badge badge-destructive">{t("accounts.codex.needsReauth")}</span>}
            {a.is_default && <span className="badge badge-outline">{t("accounts.active")}</span>}
            <Tooltip content={again}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={again} disabled={disabled || !installed} onClick={() => void run(() => useAccounts.getState().login(provider, a.id))}>
              {pending?.accountId === a.id ? <span className="account-spinner" /> : <Icon name="refresh" size={16} />}
            </button></Tooltip>
            <Tooltip content={t("accounts.remove")}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("accounts.remove")} disabled={disabled} onClick={() => setRemoving(a)}><Icon name="trash" size={16} /></button></Tooltip>
          </div>
        </div>;
      })}
      {provider === "claude" && <RunningSwitchRow />}
    </SettingsGroup>
    {removing && <Modal title={t(`accounts.${provider}.removeTitle`)} size="confirm" onClose={() => { if (!busy) setRemoving(null); }} footer={<>
      <button type="button" className="btn btn-outline" disabled={busy} onClick={() => setRemoving(null)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} onClick={() => void run(async () => { await useAccounts.getState().remove(removing.id); setRemoving(null); })}>{t("accounts.removeAccount")}</button>
    </>}><p className="ob-sub">{t(removing.source === "orca" ? "accounts.import.removeBody" : `accounts.${provider}.removeBody`)}</p>{error && <div role="alert" className="account-error"><ErrorMessage error={error} /></div>}</Modal>}
  </section>;
}

/** S-AC-7: the code Claude's page shows when the browser cannot come back, for the running sign-in; a new sign-in starts empty. */
function PasteCode({ provider }: { provider: Provider }) {
  const t = useT();
  const hint = useId();
  const [code, setCode] = useState("");
  const [sending, setSending] = useState(false);
  const [refusal, setRefusal] = useState<DescribedError | null>(null);
  const trimmed = code.trim();
  return <form className="account-code" onSubmit={e => {
    e.preventDefault();
    if (!trimmed || sending) return;
    setSending(true); setRefusal(null);
    void useAccounts.getState().sendCode(provider, trimmed)
      .catch(error => setRefusal(withErrorTitle(describeError(error), t("accounts.pasteCodeFailed"))))
      .finally(() => setSending(false));
  }}>
    <p id={hint}>{t("accounts.pasteCodeHint")}</p>
    <div className="account-link-row">
      <input className="input" aria-label={t("accounts.pasteCode")} placeholder={t("accounts.pasteCode")} aria-describedby={hint}
        aria-invalid={refusal !== null || undefined} autoComplete="off" spellCheck={false} maxLength={512} value={code} disabled={sending}
        onChange={e => { setCode(e.target.value); setRefusal(null); }} />
      <button type="submit" className="btn btn-outline btn-sm" disabled={sending || !trimmed}>{t("accounts.pasteCodeSend")}</button>
    </div>
    {refusal && <div role="alert" className="account-error"><ErrorMessage error={refusal} /></div>}
  </form>;
}

/** S-AC-16: what a Claude switch does to the running Claude terminals on the old account. */
function RunningSwitchRow() {
  const t = useT();
  const writeError = useSettingsWriteError();
  const [block, setBlock] = useSettingsBlock("accounts");
  const [error, setError] = useState<string | DescribedError>("");
  const label = t("accounts.switch.setting");
  return <SettingsRow id="accounts.switch" label={label} description={t("accounts.switch.settingDescription")} error={error}>
    <Segmented<RunningSwitch> label={label} value={block.running_claude} options={[
      { value: "ask", label: t("accounts.switch.ask") },
      { value: "restart", label: t("accounts.switch.restart") },
      { value: "keep", label: t("accounts.switch.keepOption") },
    ]} onChange={running_claude => { setError(""); setBlock({ ...block, running_claude }).catch(e => setError(writeError(e))); }} />
  </SettingsRow>;
}

export function AccountsSection({ visible }: SectionProps & { searching?: boolean }) {
  const api = useApi();
  const t = useT();
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const target = useAccounts(s => s.targetProvider);
  const imported = useAccounts(s => s.orcaImport);
  const enabled = useSettings(s => s.settings?.orca_import_enabled) ?? true;
  const [syncing, setSyncing] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const [loadError, setLoadError] = useState<string | DescribedError>("");
  useEffect(() => {
    const store = useAccounts.getState();
    void store.syncOrca().then(() => Promise.all([store.refreshHealth(), store.checkAccounts()])).catch(() => setLoadError(t("accounts.loadFailed")));
  }, [api, t]);
  useEffect(() => {
    if (!target) return;
    const container = root.current?.closest<HTMLElement>(".settings-content");
    const section = root.current?.querySelector<HTMLElement>(`#accounts-${target}`);
    if (!container || !section) return;
    // The pane jump in SettingsPage resets the scroll to the top in the same commit.
    const frame = requestAnimationFrame(() => scrollWithin(container, section, "start"));
    return () => cancelAnimationFrame(frame);
  }, [target]);
  return <div className="provider-accounts" ref={root}>
    {imported?.detected && visible("accounts.import") && <SettingsGroup><SettingsRow id="accounts.import" label={t("accounts.import.label")} description={t("accounts.import.description", { claude: imported.claude, codex: imported.codex })}>
      <Switch id="accounts.import" aria-label={t("accounts.import.label")} checked={enabled} disabled={syncing} onCheckedChange={next => {
        setSyncing(true); setLoadError("");
        const patch = { orca_import_enabled: next };
        const save = nextUi ? saveSettings(api, patch) : api.settingsSet(patch).then(settings => useSettings.getState().set(settings));
        void save.then(async () => {
          await useAccounts.getState().syncOrca();
          await useAccounts.getState().checkAccounts();
        }, e => setLoadError(writeError(e))).catch(e => setLoadError(describeError(e))).finally(() => setSyncing(false));
      }} />
    </SettingsRow></SettingsGroup>}
    {loadError && <div role="alert" className="account-error"><ErrorMessage error={loadError} /></div>}
    {(["claude", "codex"] as const).map(provider => visible(`accounts.${provider}`) && <ProviderAccounts key={provider} provider={provider} />)}
    {visible("accounts.setup") && <SettingsGroup><SettingsRow id="accounts.setup" label={t("settings.accounts.setupRow")} description={t("settings.accounts.setupDescription")}>
      <button type="button" className="btn btn-outline btn-sm" onClick={() => useAccounts.getState().openSetup()}>{t("settings.accounts.setup")}</button>
    </SettingsRow></SettingsGroup>}
  </div>;
}

export const pane = {
  id: "accounts", group: "agents", icon: "users", order: 1,
  titleKey: "settings.section.accounts", descKey: "settings.pane.accounts.description",
  entries: [
    { id: "accounts.import", titleKey: "accounts.import.label", descKey: "accounts.import.description", keywords: ["import", "login"] },
    { id: "accounts.claude", titleKey: "accounts.claude.accounts", keywords: ["login", "sign in", "default", "remove", "provider", "switch", "restart", "running terminals"] },
    { id: "accounts.switch", titleKey: "accounts.switch.setting", descKey: "accounts.switch.settingDescription", keywords: ["switch", "restart", "keep", "running terminals", "claude"] },
    { id: "accounts.codex", titleKey: "accounts.codex.accounts", keywords: ["login", "sign in", "default", "remove", "provider"] },
    { id: "accounts.setup", titleKey: "settings.accounts.setupRow", descKey: "settings.accounts.setupDescription", keywords: ["welcome", "first run", "onboarding", "install", "tools"] },
  ],
  Component: AccountsSection,
} satisfies SettingsPane;
