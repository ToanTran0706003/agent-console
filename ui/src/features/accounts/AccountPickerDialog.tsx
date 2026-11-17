import { useEffect, useId, useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { useSessions } from "../../state/sessions";
import { flash } from "../../ui/flash";
import { Modal } from "../../ui/Modal";
import { AccountStatus } from "./AccountStatus";
import "./accounts.css";

/**
 * Choosing among a provider's accounts (S-AC-11, S-AC-12). Without `sessionId` the choice is the provider's default, which
 * new sessions use (the ones already open keep their account). With it the choice is that one session's account: its agent
 * ends and the next message starts a new conversation, which the dialog says before the switch, because neither CLI can
 * resume a conversation from another login. Who is logged in under each account is read when the dialog opens.
 */
export function AccountPickerDialog(props: { provider: Provider; sessionId?: string; initialAccountId?: string; onClose: () => void }) {
  const { provider, sessionId, onClose } = props;
  const t = useT();
  const api = useApi();
  const group = useId();
  const accounts = useAccounts(s => s.list).filter(a => a.provider === provider);
  const sessionAccount = useSessions(s => (sessionId ? s.byId[sessionId]?.account_id : undefined));
  // a session that follows the default is on the default
  const current = (sessionId ? sessionAccount : null) ?? accounts.find(a => a.is_default)?.id ?? null;
  const [picked, setPicked] = useState<string | null>(props.initialAccountId ?? null);
  const choice = picked ?? current;
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void useAccounts
      .getState()
      .load()
      .then(() => useAccounts.getState().checkAccounts(provider));
  }, [provider]);

  const submit = async () => {
    if (busy || choice === null || choice === current) return;
    setBusy(true);
    setError("");
    try {
      if (sessionId) {
        useSessions.getState().upsert(await api.sessionSetAccount(sessionId, choice));
      } else {
        await useAccounts.getState().setDefault(choice);
        const label = accounts.find(a => a.id === choice)?.label ?? choice;
        flash(t("accounts.defaultSet", { provider: t(`status.provider.${provider}`), label }));
      }
      onClose();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  return (
    <Modal
      title={sessionId ? t("accounts.pick.titleSession") : t("accounts.pick.titleDefault", { provider: t(`status.provider.${provider}`) })}
      width={480}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="acc-btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="acc-btn primary" disabled={busy || choice === null || choice === current} onClick={() => void submit()}>
            {t("accounts.pick.submit")}
          </button>
        </>
      }
    >
      <p className="ob-sub">{sessionId ? t("accounts.pick.helpSession") : t("accounts.pick.helpDefault")}</p>
      <div className="pick-list" role="radiogroup" aria-label={t("accounts.pick.list")}>
        {accounts.map(a => (
          <label className="pick-row" key={a.id}>
            <input type="radio" name={group} checked={choice === a.id} onChange={() => setPicked(a.id)} />
            <span className="pick-main">
              <span>
                <b>{a.label}</b>
                {a.id === current ? <small className="settings-badge">{t("accounts.pick.current")}</small> : null}
              </span>
              <AccountStatus provider={a.provider} configDir={a.config_dir} />
            </span>
          </label>
        ))}
      </div>
      {error ? (
        <p role="alert" className="login-note bad">
          {error}
        </p>
      ) : null}
    </Modal>
  );
}
