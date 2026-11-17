import { useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { statusKey, useAccounts } from "../../state/accounts";
import { Modal } from "../../ui/Modal";
import { AccountStatus } from "./AccountStatus";
import { LoginTerminal } from "./LoginTerminal";
import "./accounts.css";

type Phase = { name: "running" } | { name: "ended"; code: number | null } | { name: "failed"; message: string };

/**
 * Logging in to one account (S-AC-7): the CLI's own sign-in in a terminal, with the account's login folder in its
 * environment (`configDir` null: the CLI's own default folder). When the sign-in ends the status is read again and shown,
 * so the person sees whether it worked; cancelling ends the sign-in and reads the status too, because a login can have
 * been made a moment before. The app never sees the password, the code or the token: only the CLI does.
 */
export function LoginDialog(props: { provider: Provider; configDir: string | null; label: string; onClose: () => void }) {
  const { provider, configDir, label, onClose } = props;
  const t = useT();
  const [phase, setPhase] = useState<Phase>({ name: "running" });
  // a new run is a new terminal: the old one ends its sign-in when it goes
  const [run, setRun] = useState(0);
  const status = useAccounts(s => s.status[statusKey(provider, configDir)]);
  const loggedIn = typeof status === "object" && status.state === "logged_in";
  const check = () => void useAccounts.getState().check(provider, configDir);

  const cancel = () => {
    if (phase.name === "running") check();
    onClose();
  };
  const again = () => {
    setPhase({ name: "running" });
    setRun(r => r + 1);
  };

  return (
    <Modal
      title={t("login.title", { account: label })}
      width={640}
      onClose={cancel}
      footer={
        phase.name === "running" ? (
          <button type="button" className="acc-btn" onClick={cancel}>
            {t("login.cancel")}
          </button>
        ) : (
          <>
            {phase.name === "failed" || !loggedIn ? (
              <button type="button" className="acc-btn" onClick={again}>
                {t("login.tryAgain")}
              </button>
            ) : null}
            <button type="button" className="acc-btn primary" onClick={onClose}>
              {t(phase.name === "failed" ? "common.close" : "login.done")}
            </button>
          </>
        )
      }
    >
      {phase.name === "failed" ? (
        <p role="alert" className="login-note bad">
          {phase.message}
        </p>
      ) : (
        <>
          <LoginTerminal
            key={run}
            provider={provider}
            configDir={configDir}
            onEnded={code => {
              setPhase({ name: "ended", code });
              check();
            }}
            onFailed={message => setPhase({ name: "failed", message })}
          />
          {phase.name === "running" ? (
            <p className="login-note">{t("login.waiting")}</p>
          ) : (
            <div className="login-note" role="status">
              {phase.code === null ? t("login.ended") : phase.code !== 0 ? t("login.endedCode", { code: phase.code }) : null}{" "}
              <AccountStatus provider={provider} configDir={configDir} />
            </div>
          )}
        </>
      )}
    </Modal>
  );
}
