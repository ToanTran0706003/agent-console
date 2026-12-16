import { useState } from "react";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { SignIns } from "./SignIns";
import { Modal } from "../../ui/Modal";
import type { ReactNode } from "react";

const docs = {
  claude: "https://docs.anthropic.com/en/docs/claude-code/setup",
  codex: "https://github.com/openai/codex",
};

export function Welcome({ children }: { children: ReactNode }) {
  const t = useT();
  const api = useApi();
  const info = useAccounts(s => s.appInfo);
  const [accounts, showAccounts] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  async function run(action: () => Promise<void>) {
    setFailed(false);
    setBusy(true);
    try { await action(); }
    catch { setFailed(true); }
    finally { setBusy(false); }
  }

  const finish = () => run(async () => {
    if (!useSettings.getState().settings?.onboarding_done)
      useSettings.getState().set(await api.settingsSet({ onboarding_done: true }));
    useAccounts.getState().closeSetup();
  });
  return <Modal title={t("next.accounts.welcome")} size="list" onClose={finish} closeDisabled={busy}
    footer={<>
      <button disabled={busy} onClick={finish}>{t("onboarding.skip")}</button>
      <button disabled={busy} className="account-primary" onClick={accounts ? finish : () => showAccounts(true)}>
        {t(accounts ? "onboarding.finish" : "next.accounts.continue")}
      </button>
    </>}>
    <div className="account-panel" aria-busy={busy}>
      {failed && <div role="alert">{t("next.accounts.failed")}</div>}
      {accounts ? children : <>
        <p>{t("a2a.onboardingIntro")}</p>
        <SignIns />
        {(["git", "claude", "codex"] as const).map(tool => {
          const version = info?.[`${tool}_version`];
          return <div className="account-line" key={tool}>
            <span className="account-name">{t(tool === "git" ? "next.accounts.git" : `next.provider.${tool}`)}</span>
            <span>{version ?? t(info ? "onboarding.notInstalled" : "accounts.status.unknown")}</span>
            {!version && tool !== "git" && <button disabled={busy} onClick={() => run(() => api.openDocsUrl(docs[tool]))}>
              {t("next.accounts.help")}
            </button>}
          </div>;
        })}
        {info && !info.git_version && <p>{t("onboarding.hint.git")}</p>}
        <button disabled={busy} onClick={() => run(useAccounts.getState().refreshHealth)}>{t("next.accounts.refresh")}</button>
      </>}
    </div>
  </Modal>;
}
