import { useEffect, useState } from "react";
import type { Account } from "../../bindings/Account";
import type { Provider } from "../../bindings/Provider";
import { useT, type Key } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { statusKey, useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { Modal } from "../../ui/Modal";
import { AccountStatus } from "../accounts/AccountStatus";
import "../accounts/accounts.css";

const PROVIDERS: Provider[] = ["claude", "codex"];
/** What the app needs on the machine: the name, where its version is in the health report, and how to get it. */
const TOOLS = [
  { id: "git", name: "settings.about.git", hint: "onboarding.hint.git" },
  { id: "claude", name: "agent.claude", hint: "onboarding.hint.claude" },
  { id: "codex", name: "agent.codex", hint: "onboarding.hint.codex" },
] as const satisfies readonly { id: "git" | Provider; name: Key; hint: Key }[];

/** Reads the tools, then who is logged in under the default login of each tool that is there and under every account. */
async function checkEverything() {
  const store = useAccounts.getState();
  await Promise.all([store.load(), store.refreshHealth()]);
  const { health, list } = useAccounts.getState();
  const logins = new Map<string, [Provider, string | null]>();
  for (const provider of PROVIDERS) if (health === null || health[provider] !== null) logins.set(statusKey(provider, null), [provider, null]);
  for (const a of list) logins.set(statusKey(a.provider, a.config_dir), [a.provider, a.config_dir]);
  await Promise.all([...logins.values()].map(([provider, configDir]) => store.check(provider, configDir)));
}

/** One login: the provider's default one (with or without an account for it yet) or an account's own folder. */
function LoginRow(props: { provider: Provider; configDir: string | null; account?: Account }) {
  const { provider, configDir, account } = props;
  const t = useT();
  const api = useApi();
  const entry = useAccounts(s => s.status[statusKey(provider, configDir)]);
  const installed = useAccounts(s => s.health === null || s.health[provider] !== null);
  const [error, setError] = useState("");
  const name = account?.label ?? t(`agent.${provider}`);
  const loggedIn = typeof entry === "object" && entry.state === "logged_in";
  const reading = entry === undefined || entry === "checking";

  const use = async () => {
    try {
      useAccounts.getState().set(await api.accountAdd(provider, t(`status.provider.${provider}`), null));
      setError("");
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <li aria-label={name} className="ob-row">
      <b className="ob-name">{name}</b>
      <AccountStatus provider={provider} configDir={configDir} />
      {installed ? (
        <span className="ob-actions">
          {account ? <small className="settings-badge">{t("onboarding.inUse")}</small> : null}
          {!reading && !loggedIn ? (
            <button
              type="button"
              className="acc-btn sm"
              onClick={() => useAccounts.getState().openDialog({ kind: "login", provider, configDir, label: name })}
            >
              {t("settings.accounts.logIn")}
            </button>
          ) : null}
          {loggedIn && !account ? (
            <button type="button" className="acc-btn sm" onClick={() => void use()}>
              {t("onboarding.use")}
            </button>
          ) : null}
        </span>
      ) : null}
      {error ? (
        <p role="alert" className="ob-hint bad">
          {error}
        </p>
      ) : null}
    </li>
  );
}

/**
 * The welcome flow (S-OB-3) for a first run and for "Run setup again": are Git, Claude Code and Codex installed (with how to
 * install what is not), and is each logged in. A login that exists on this machine is used as it is, with no sign-in; one
 * that does not is made with the CLI's own sign-in in a terminal (`LoginDialog`). Finishing or skipping turns
 * `onboarding_done` on (S-OB-1), so it is not asked again; it can be run again from Settings › Accounts.
 */
export function OnboardingDialog(props: { onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const health = useAccounts(s => s.health);
  const list = useAccounts(s => s.list);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void checkEverything();
  }, [api]);

  const finish = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      if (useSettings.getState().settings?.onboarding_done !== true) useSettings.getState().set(await api.settingsSet({ onboarding_done: true }));
      props.onClose();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  const logins = PROVIDERS.flatMap(provider => {
    const own = list.filter(a => a.provider === provider);
    return [
      { provider, configDir: null, account: own.find(a => a.config_dir === null) },
      ...own.filter(a => a.config_dir !== null).map(a => ({ provider, configDir: a.config_dir, account: a })),
    ];
  });

  return (
    <Modal
      title={t("onboarding.title")}
      width={560}
      onClose={() => void finish()}
      footer={
        <>
          <button type="button" className="acc-btn" disabled={busy} onClick={() => void finish()}>
            {t("onboarding.skip")}
          </button>
          <button type="button" className="acc-btn primary" disabled={busy} onClick={() => void finish()}>
            {t("onboarding.finish")}
          </button>
        </>
      }
    >
      <p className="ob-sub">{t("onboarding.intro")}</p>
      <div className="ob-head">
        <h3>{t("onboarding.tools")}</h3>
        <button type="button" className="acc-btn sm" onClick={() => void checkEverything()}>
          {t("settings.accounts.refresh")}
        </button>
      </div>
      <ul className="ob-list" aria-label={t("onboarding.tools")}>
        {TOOLS.map(tool => {
          const version = health?.[tool.id] ?? null;
          return (
            <li key={tool.id} aria-label={t(tool.name)} className="ob-row">
              <b className="ob-name">{t(tool.name)}</b>
              {version !== null ? (
                <span className="acc-status ok">{version}</span>
              ) : health !== null ? (
                <>
                  <span className="acc-status bad">{t("onboarding.notInstalled")}</span>
                  <small className="ob-hint">{t(tool.hint)}</small>
                </>
              ) : null}
            </li>
          );
        })}
      </ul>
      <div className="ob-head">
        <h3>{t("onboarding.accounts")}</h3>
        <button type="button" className="acc-btn sm" onClick={() => useAccounts.getState().openDialog({ kind: "add" })}>
          {t("onboarding.addAnother")}
        </button>
      </div>
      <ul className="ob-list" aria-label={t("onboarding.accounts")}>
        {logins.map(l => (
          <LoginRow key={statusKey(l.provider, l.configDir)} {...l} />
        ))}
      </ul>
      {error ? (
        <p role="alert" className="login-note bad">
          {error}
        </p>
      ) : null}
    </Modal>
  );
}
