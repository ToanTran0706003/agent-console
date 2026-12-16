import { composing } from "../../ui/hotkeys";
import { useLayoutEffect, useRef, useState } from "react";
import type { Provider } from "../../bindings/Provider";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { Modal } from "../../ui/Modal";

export function loginFailure(error: unknown) {
  const { code, detail } = describeError(error);
  if (code === "reauth_other_account") return t("next.accounts.wrongIdentity");
  if (code === "timeout" || /took too long|expired/i.test(detail)) return t("next.accounts.expired");
  if (code?.endsWith("account_exists")) return t("next.accounts.duplicate");
  return t("next.accounts.verify");
}

export function LoginDialog({ provider }: { provider: Provider }) {
  const t = useT();
  const api = useApi();
  const store = useAccounts();
  const pending = store.pending[provider];
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [sent, setSent] = useState(false);
  const [failed, setFailed] = useState(false);
  useLayoutEffect(() => {
    const field = input.current;
    return () => { if (field) field.value = ""; };
  }, [pending?.url]);
  if (!pending) return null;
  async function run(action: () => Promise<void>) {
    setBusy(true);
    setFailed(false);
    try { await action(); }
    catch { setFailed(true); }
    finally { setBusy(false); }
  }
  const cancel = () => {
    if (input.current) input.current.value = "";
    void run(() => store.cancel(provider));
  };
  return <Modal size="form" title={t("login.title", { account: t(`next.provider.${provider}`) })}
    onClose={cancel} closeDisabled={busy}>
    <form className="account-panel" aria-busy={busy} onSubmit={event => {
      event.preventDefault();
      if (busy || !input.current || !input.current.value.trim()) return;
      const code = input.current.value;
      input.current.value = "";
      void run(async () => { await store.sendCode(provider, code); setSent(true); });
    }}>
      <p>{t("next.accounts.waiting")}</p>
      {import.meta.env.DEV && !("__TAURI_INTERNALS__" in window) && <p>{t("next.accounts.preview")}</p>}
      {failed && <div role="alert">{t("next.accounts.failed")}</div>}
      {pending.url ? <button type="button" disabled={busy} onClick={() => run(() => api.openLoginUrl(pending.url!))}>
        {t("accounts.open")}
      </button> : <span role="status">{t("accounts.status.checking")}</span>}
      {provider === "claude" && pending.url && <label>{t("next.accounts.code")}
        <input type="password" autoComplete="off" ref={input} maxLength={512} required disabled={busy}
          onKeyDown={event => { if (composing(event) && event.key === "Enter") event.preventDefault(); }} />
      </label>}
      {sent && <div role="status">{t("next.accounts.sent")}</div>}
      <div className="account-buttons">
        <button type="button" disabled={busy} onClick={cancel}>{t("login.cancel")}</button>
        {provider === "claude" && pending.url && <button disabled={busy} className="account-primary">{t("next.accounts.submit")}</button>}
      </div>
    </form>
  </Modal>;
}
