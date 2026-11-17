import { useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { Modal } from "../../ui/Modal";
import "./accounts.css";

/**
 * "Sign in with another account" (S-AC-3): a provider and a name make an account with a login folder of its own (the core
 * makes the folder), and the sign-in for it opens in place of this dialog. A name the provider already has is refused here.
 */
export function AddLoginDialog(props: { onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const [provider, setProvider] = useState<Provider>("claude");
  const [label, setLabel] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const name = label.trim();

  const submit = async () => {
    if (busy || !name) return;
    setBusy(true);
    setError("");
    try {
      const list = await api.accountAddIsolated(provider, name);
      useAccounts.getState().set(list);
      const made = list.find(a => a.provider === provider && a.label === name);
      // one dialog at a time: the sign-in takes this one's place
      useAccounts.getState().openDialog({ kind: "login", provider, configDir: made?.config_dir ?? null, label: name });
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  return (
    <Modal
      title={t("accounts.add.title")}
      width={480}
      onClose={props.onClose}
      footer={
        <>
          <button type="button" className="acc-btn" onClick={props.onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="acc-btn primary" disabled={busy || !name} onClick={() => void submit()}>
            {t("accounts.add.submit")}
          </button>
        </>
      }
    >
      <form
        className="acc-form"
        onSubmit={e => {
          e.preventDefault();
          void submit();
        }}
      >
        <p className="ob-sub">{t("accounts.add.help")}</p>
        <label htmlFor="acc-add-provider">{t("settings.accounts.provider")}</label>
        <select id="acc-add-provider" value={provider} onChange={e => setProvider(e.target.value as Provider)}>
          <option value="claude">{t("agent.claude")}</option>
          <option value="codex">{t("agent.codex")}</option>
        </select>
        <label htmlFor="acc-add-label">{t("settings.accounts.label")}</label>
        <input id="acc-add-label" value={label} onChange={e => setLabel(e.target.value)} />
        {error ? (
          <p role="alert" className="login-note bad">
            {error}
          </p>
        ) : null}
      </form>
    </Modal>
  );
}
