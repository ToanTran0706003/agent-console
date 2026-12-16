import { useEffect, useState } from "react";
import type { Account } from "../../bindings/Account";
import type { Provider } from "../../bindings/Provider";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { accountDisplayLabel, statusKey, useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { Modal } from "../../ui/Modal";
import { ProviderMark } from "../ProviderMark";
import type { Action } from "../shortcuts";
import { LoginDialog, loginFailure } from "./LoginDialog";
import { SwitchAccount } from "./SwitchAccount";
import { SignIns } from "./SignIns";
import { Welcome } from "./Welcome";
import "./Accounts.css";

const providers = ["claude", "codex"] as const;

export function accountsAction(): Action {
  return { id: "accounts", label: t("settings.section.accounts"), icon: "users", run: () => useUi.getState().openSettingsTarget({ pane: "accounts", intent: "manage" }) };
}

export function accountCommands(): Action[] {
  return [accountsAction(), { id: "accounts-setup", label: t("next.accounts.setup"), run: useAccounts.getState().openSetup },
    ...providers.map(provider => ({
      id: "accounts-add-" + provider, label: t("accounts.add") + " · " + t(`next.provider.${provider}`),
      run: () => useUi.getState().openSettingsTarget({ pane: "accounts", intent: "add", sectionId: provider }),
    }))];
}

export function Accounts({ manage = false, closeManage }: { manage?: boolean; closeManage?: () => void } = {}) {
  const t = useT();
  const api = useApi();
  useEffect(() => () => {
    for (const login of Object.values(useAccounts.getState().pending))
      void api.accountLoginCancel(login.requestId).catch(() => undefined);
  }, [api]);
  const target = useUi(s => s.settingsTarget);
  const open = manage || target?.pane === "accounts" && (target.intent === "manage" || target.intent === "add");
  const first = useSettings(s => s.settings?.onboarding_done === false);
  const setup = useAccounts(s => s.setupOpen);
  const pending = useAccounts(s => s.pending);
  const provider = providers.find(p => pending[p]);
  return <>
    {open && !setup && <Modal title={t("accounts.pageTitle")} size="list" autoFocusClose closeLabel={t("common.close")} onClose={manage ? closeManage! : useUi.getState().closeSettings}>
      <AccountList showSetup />
    </Modal>}
    {(first || setup) && <Welcome><AccountList /></Welcome>}
    {provider && <LoginDialog key={pending[provider]?.requestId} provider={provider} />}
    <SwitchAccount />
  </>;
}

function AccountList({ showSetup = false }: { showSetup?: boolean }) {
  const api = useApi();
  const t = useT();
  const store = useAccounts();
  const enabled = useSettings(s => s.settings?.orca_import_enabled);
  const [warnings, setWarnings] = useState<string[]>([]);
  const [attempt, retry] = useState(0);
  const [phase, setPhase] = useState<"loading" | "ready" | "failed">("loading");
  const loading = phase === "loading";
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [remove, setRemove] = useState<Account>();

  useEffect(() => {
    let live = true;
    setPhase("loading");
    setError("");
    void Promise.all([api.accountsList(), api.accountsEnvWarning()]).then(async ([accounts, names]) => {
      if (!live) return;
      setWarnings(names);
      useAccounts.getState().set(accounts);
      if (useSettings.getState().settings?.orca_import_enabled) await useAccounts.getState().syncOrca();
      if (!live) return;
      for (const a of useAccounts.getState().list) void useAccounts.getState().check(a.provider, a.config_dir);
      setPhase("ready");
    }).catch(() => { if (live) setPhase("failed"); });
    return () => { live = false; };
  }, [api, attempt, t]);

  async function run(action: () => Promise<void>, login = false) {
    setBusy(true);
    setError("");
    try { await action(); }
    catch (e) {
      const detail = describeError(e);
      setError(login ? loginFailure(e) : detail.detail.includes("Stop the affected team") ? t("next.accounts.team")
        : detail.code ? detail.title : t("next.accounts.failed"));
    } finally { setBusy(false); }
  }
  function signIn(provider: Provider, account?: Account) {
    void run(() => store.login(provider, account?.id), true);
  }
  useEffect(() => {
    const target = useUi.getState().settingsTarget;
    const provider = providers.find(p => p === target?.sectionId);
    if (phase !== "ready" || error || !provider || target?.intent !== "add" || store.appInfo?.[`${provider}_version`] === null) return;
    useUi.setState({ settingsTarget: { pane: "accounts", intent: "manage" } });
    signIn(provider);
  }, [phase, error]);

  function row(provider: Provider, account?: Account) {
    const status = store.status[statusKey(provider, account?.config_dir ?? null)];
    const active = account ? account.is_default : !store.list.some(a => a.provider === provider && a.is_default);
    const linked = account?.source === "orca";
    const label = account ? accountDisplayLabel(account, store.list) : t("next.accounts.default");
    const detail = typeof status !== "object" ? t(status === "failed" ? "accounts.status.failed" : "accounts.status.checking")
      : status.state === "logged_out" ? t("accounts.signedOut") : status.state === "unknown" ? t("accounts.status.unknown")
      : account ? account.organization || t("accounts.status.loggedIn") : status.email || t("host.local");
    return <div className="account-line" key={account?.id ?? provider}>
      <div className="account-name">
        <div title={label}>{label}</div>
        <small title={detail}>{account && t(linked ? "accounts.import.badge" : "next.accounts.isolated")}{account && " · "}{detail}</small>
      </div>
      <div className="account-buttons">
        {active ? <span className="account-active">{t("accounts.active")}</span>
          : <button disabled={busy || status === "failed" || !!account && typeof status === "object" && status.state === "logged_out"}
            onClick={() => run(() => store.select(provider, account?.id ?? null))}>{t("accounts.pick.submit")}</button>}
        {account && !linked && <button disabled={busy} onClick={() => signIn(provider, account)}>
          {t("accounts.signInAgain")}
        </button>}
        {account && <button className="account-remove" disabled={busy} onClick={() => { setError(""); setRemove(account); }}>
          {t("accounts.remove")}
        </button>}
      </div>
    </div>;
  }
  return <div className="account-panel account-list" aria-busy={busy || loading}>
    <p>{t("next.accounts.localOnly")}</p>
    <SignIns key={attempt} />
    {warnings.map(name => <div role="alert" key={name}>{t("accounts.claude.envWarning", { name })}</div>)}
    {phase === "failed" && <div role="alert">{t("accounts.loadFailed")}</div>}
    {error && !remove && <div role="alert">{error}</div>}
    {loading ? <div role="status">{t("next.frame.loading")}</div> : <>
      {phase === "ready" && providers.map(provider => {
        const accounts = store.list.filter(a => a.provider === provider);
        const missing = store.appInfo?.[`${provider}_version`] === null;
        return <section key={provider} aria-label={t(`accounts.${provider}.accounts`)}>
          <div className="account-line">
            <ProviderMark agent={provider} /><strong className="account-name">{t(`next.provider.${provider}`)}</strong>
            <button disabled={busy || missing} onClick={() => signIn(provider)}>{t("accounts.add")}</button>
          </div>
          {missing && <div role="alert">{t("onboarding.notInstalled")}</div>}
          {row(provider)}
          {accounts.map(account => row(provider, account))}
          {!accounts.length && <small>{t("next.accounts.empty")}</small>}
        </section>;
      })}
      <div className="account-line account-footer">
        <label><input type="checkbox" checked={!!enabled} disabled={busy || phase === "failed"} onChange={event => {
          const next = event.target.checked;
          void run(async () => {
            useSettings.getState().set(await api.settingsSet({ orca_import_enabled: next }));
            await store.syncOrca();
            await store.checkAccounts();
          });
        }} />{t("accounts.import.label")}</label>
        <div className="account-buttons">
          <button disabled={busy} onClick={() => retry(attempt + 1)}>{t(error || phase === "failed" ? "next.frame.retry" : "next.accounts.refresh")}</button>
          {showSetup && <button disabled={busy} onClick={store.openSetup}>{t("next.accounts.setup")}</button>}
        </div>
      </div>
    </>}
    {remove && <Modal role="alertdialog" size="confirm" title={t(`accounts.${remove.provider}.removeTitle`)}
      closeDisabled={busy} onClose={() => { setRemove(undefined); setError(""); }}
      footer={<>
        <button disabled={busy} onClick={() => { setRemove(undefined); setError(""); }}>{t("common.cancel")}</button>
        <button disabled={busy} className="btn-destructive" onClick={() => run(async () => {
          await store.remove(remove.id);
          setRemove(undefined);
        })}>{t("accounts.remove")}</button>
      </>}>
      <div className="account-panel">
        <div className="account-name" title={remove.label}>{remove.label}</div>
        <p>{t(remove.source === "orca" ? "accounts.import.removeBody" : `accounts.${remove.provider}.removeBody`)}</p>
        {error && <div role="alert">{error}</div>}
      </div>
    </Modal>}
  </div>;
}
