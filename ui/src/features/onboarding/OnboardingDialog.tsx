import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT, type Key } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { statusKey, useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { Modal } from "../../ui/Modal";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { flash } from "../../ui/flash";
import "../accounts/accounts.css";

const PROVIDERS: Provider[] = ["claude", "codex"];
/** What the app needs on the machine: the name, where its version is in the health report, and how to get it. */
const TOOLS = [
  { id: "git", name: "settings.about.git", docs: null },
  { id: "claude", name: "agent.claude", docs: "https://docs.anthropic.com/en/docs/claude-code/setup" },
  { id: "codex", name: "agent.codex", docs: "https://github.com/openai/codex" },
] as const satisfies readonly { id: "git" | Provider; name: Key; docs: string | null }[];

/** Reads the tools, then who is logged in under the default login of each tool that is there and under every account. */
export async function checkEverything() {
  const store = useAccounts.getState();
  await Promise.all([store.load(), store.refreshHealth()]);
  const { health, list } = useAccounts.getState();
  const logins = new Map<string, [Provider, string | null]>();
  for (const provider of PROVIDERS) if (health === null || health[provider] !== null) logins.set(statusKey(provider, null), [provider, null]);
  for (const a of list) logins.set(statusKey(a.provider, a.config_dir), [a.provider, a.config_dir]);
  await Promise.all([...logins.values()].map(([provider, configDir]) => store.check(provider, configDir)));
}

/** A compact provider summary; account selection and management stay in Settings. */
export function ProviderLogin({ provider, onError, defaultOnly = false }: { provider: Provider; onError: (message: DescribedError) => void; defaultOnly?: boolean }) {
  const t = useT();
  const api = useApi();
  const list = useAccounts(s => s.list);
  const statuses = useAccounts(s => s.status);
  const pending = useAccounts(s => s.pending[provider]);
  const health = useAccounts(s => s.health);
  const own = list.filter(a => a.provider === provider);
  const active = own.find(a => a.is_default);
  const system = statuses[statusKey(provider, null)];
  const signed = (entry: typeof system) => typeof entry === "object" && entry.state === "logged_in";
  const fallback = own.find(a => signed(statuses[statusKey(provider, a.config_dir)]));
  const account = active ?? (defaultOnly || signed(system) ? undefined : fallback);
  const entry = account ? statuses[statusKey(provider, account.config_dir)] : system;
  const signedIn = signed(entry);
  const email = typeof entry === "object" ? entry.email : null;
  const reading = (!entry && health?.[provider] !== null) || entry === "checking";
  const label = reading ? t("accounts.status.checking") : signedIn ? email ?? account?.label ?? t("accounts.status.apiKey") : t("a2a.signedOut");
  const signIn = async () => {
    if (pending?.url) return api.openLoginUrl(pending.url);
    const before = new Set(list.map(a => a.id));
    await useAccounts.getState().login(provider, account?.id);
    // A new Claude login is isolated. The guide promises a usable default login, so select the one just created.
    if (defaultOnly && !account) {
      const added = useAccounts.getState().list.find(a => a.provider === provider && !before.has(a.id));
      if (added && !added.is_default) await useAccounts.getState().select(provider, added.id);
    }
  };
  return <section className="ob-row ob-login" aria-label={t(`status.provider.${provider}`)}>
    <span className="ob-name">{t(`status.provider.${provider}`)}</span>
    <Tooltip content={label}><span className="ob-login-label" tabIndex={0} aria-label={label}>{label}</span></Tooltip>
    {!signedIn ? <button type="button" className="btn btn-outline btn-sm" disabled={reading || health?.[provider] === null || (!!pending && !pending.url)} aria-busy={!!pending}
      onClick={() => void signIn().catch(e => onError(describeError(e)))}>{t("a2a.signIn")}</button> : null}
  </section>;
}

/** The same tool rows serve the welcome dialog and the persistent setup guide. */
export function ToolRows({ onError }: { onError: (message: DescribedError) => void }) {
  const t = useT(), api = useApi();
  const health = useAccounts(s => s.health);
  return <ul className="ob-list" aria-label={t("onboarding.tools")}>
    {TOOLS.map(tool => {
      const version = health?.[tool.id] ?? null;
      return <li key={tool.id} aria-label={t(tool.name)} className="ob-row">
        <span className="ob-name">{t(tool.name)}</span>
        {version !== null ? <Tooltip content={version}><span className="acc-status ok badge badge-success" aria-label={version}>
          <Icon name="check" size={12} /><span className="acc-status-text">{version}</span>
        </span></Tooltip> : health !== null ? <>
          <span className="acc-status badge badge-outline ob-missing"><Icon name="alert" size={12} /><span className="acc-status-text">{t("onboarding.notInstalled")}</span></span>
          {tool.docs ? <button type="button" className="btn btn-link btn-sm" onClick={() => void api.openDocsUrl(tool.docs).catch(e => onError(describeError(e)))}>{t("a2a.installHelp")}</button> : null}
        </> : null}
      </li>;
    })}
  </ul>;
}

/**
 * The welcome flow (S-OB-3) for a first run and for "Run setup again": are Git, Claude Code and Codex installed (with how to
 * install what is not), and is each logged in. Existing logins are shown as they are; a missing login uses the accounts
 * store's sign-in action. Finishing or skipping turns
 * `onboarding_done` on (S-OB-1), so it is not asked again; it can be run again from Settings › Accounts.
 */
export function OnboardingDialog(props: { onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const [error, setError] = useState<string | DescribedError>("");
  const [busy, setBusy] = useState(false);
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    void checkEverything().catch(e => setError(describeError(e)));
  }, [api]);

  const finish = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      if (useSettings.getState().settings?.onboarding_done !== true) useSettings.getState().set(await api.settingsSet({ onboarding_done: true }));
      props.onClose();
      return true;
    } catch (e) {
      setError(describeError(e));
      setBusy(false);
      return false;
    }
  };

  // ponytail: the existing Add project dialog does the picking (repo, several repos, plain folder, clone, new),
  // and its returnTo opens Create worktree with the new project: one click more than a bare picker, no second copy.
  const getStarted = async () => {
    const firstRun = useSettings.getState().settings?.onboarding_done === false;
    if (!(await finish()) || !firstRun) return;
    try {
      const { loaded, projects } = useProjects.getState();
      if ((loaded ? projects : await api.projectsList()).length > 0) return;
      // the Bắt đầu button leaves with this dialog: make the empty screen's Add project the opener focus returns to
      document.querySelector<HTMLButtonElement>('[data-testid="shell-empty"] .btn-default')?.focus();
      useUi.getState().openDialog({ kind: "addProject", returnTo: "createWorktree" });
    } catch (e) {
      flash(describeError(e), { kind: "error" });
    }
  };

  return (
    <Modal
      title={t("onboarding.title")}
      size="list"
      description={t("a2a.onboardingIntro")}
      closeLabel={t("common.close")}
      onClose={() => void finish()}
      footer={
        <>
          <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => void finish()}>
            {t("onboarding.skip")}
          </button>
          <button type="button" className="btn btn-default" disabled={busy} aria-busy={busy} onClick={() => void getStarted()}>
            {t("a2a.getStarted")}
          </button>
        </>
      }
    >
      <div className="ob-compact">
      <div className="ob-head">
        <h3>{t("onboarding.tools")}</h3>
        <button type="button" className="btn btn-outline btn-sm" disabled={checking} aria-busy={checking} onClick={() => {
          setChecking(true); setError("");
          void checkEverything().catch(e => setError(describeError(e))).finally(() => setChecking(false));
        }}>
          <Icon name="refresh" />
          {t("settings.accounts.refresh")}
        </button>
      </div>
      <ToolRows onError={setError} />
      <div className="ob-head">
        <h3>{t("a2a.signIn")}</h3>
      </div>
      <div className="ob-list">{PROVIDERS.map(provider => <ProviderLogin key={provider} provider={provider} onError={setError} />)}</div>
      <button type="button" className="btn btn-link btn-sm ob-manage" disabled={busy} onClick={() => void finish().then(done => { if (done) useUi.getState().openSettings("accounts"); })}>{t("a2a.manageAccounts")}</button>
      {error ? (
        <div role="alert" className="login-note bad">
          <Icon name="alert" size={12} />
          <ErrorMessage error={error} />
        </div>
      ) : null}
      </div>
    </Modal>
  );
}
