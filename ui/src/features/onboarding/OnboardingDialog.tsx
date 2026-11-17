import { useEffect, useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT, type Key } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { statusKey, useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { Modal } from "../../ui/Modal";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { ProviderAccounts } from "../settings/sections/AccountsSection";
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
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void checkEverything().catch(e => setError(errorText(e)));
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

  return (
    <Modal
      title={t("onboarding.title")}
      size="list"
      description={t("onboarding.intro")}
      closeLabel={t("common.close")}
      onClose={() => void finish()}
      footer={
        <>
          <button type="button" className="btn btn-outline" disabled={busy} onClick={() => void finish()}>
            {t("onboarding.skip")}
          </button>
          <button type="button" className="btn btn-default" disabled={busy} aria-busy={busy} onClick={() => void finish()}>
            {t("onboarding.finish")}
          </button>
        </>
      }
    >
      <div className="ob-head">
        <h3>{t("onboarding.tools")}</h3>
        <button type="button" className="btn btn-outline btn-sm" onClick={() => void checkEverything()}>
          <Icon name="refresh" />
          {t("settings.accounts.refresh")}
        </button>
      </div>
      <ul className="ob-list" aria-label={t("onboarding.tools")}>
        {TOOLS.map(tool => {
          const version = health?.[tool.id] ?? null;
          return (
            <li key={tool.id} aria-label={t(tool.name)} className="ob-row">
              <span className="ob-name">{t(tool.name)}</span>
              {version !== null ? (
                <Tooltip content={version}>
                  <span className="acc-status ok badge badge-success" aria-label={version}>
                    <Icon name="check" size={12} />
                    <span className="acc-status-text">{version}</span>
                  </span>
                </Tooltip>
              ) : health !== null ? (
                <>
                  <span className="acc-status bad badge badge-destructive">
                    <Icon name="alert" size={12} />
                    <span className="acc-status-text">{t("onboarding.notInstalled")}</span>
                  </span>
                  <small className="ob-hint">{t(tool.hint)}</small>
                </>
              ) : null}
            </li>
          );
        })}
      </ul>
      <div className="ob-head">
        <h3>{t("onboarding.accounts")}</h3>
      </div>
      <div className="provider-accounts">{PROVIDERS.map(provider => <ProviderAccounts key={provider} provider={provider} />)}</div>
      {error ? (
        <p role="alert" className="login-note bad">
          <Icon name="alert" size={12} />
          {error}
        </p>
      ) : null}
    </Modal>
  );
}
