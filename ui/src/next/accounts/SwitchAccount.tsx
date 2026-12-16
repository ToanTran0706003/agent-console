import { useEffect, useState } from "react";
import type { SwitchReview } from "../../bindings/SwitchReview";
import type { SwitchAsk } from "../../bindings/SwitchAsk";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useAccounts } from "../../state/accounts";
import { Modal } from "../../ui/Modal";

export function SwitchAccount() {
  const api = useApi();
  const [review, setReview] = useState<SwitchReview>();
  useEffect(() => api.on("account-switch-review", setReview), [api]);
  return review ? <SwitchDialog key={review.review.id} request={review}
    close={() => setReview(current => current === review ? undefined : current)} /> : null;
}

function SwitchDialog({ request, close }: { request: SwitchReview; close(): void }) {
  const t = useT();
  const api = useApi();
  const [offer, setOffer] = useState<SwitchAsk>();
  const [selected, setSelected] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [failure, fail] = useState<"review" | "answer" | "reload">();
  const ask = offer ?? request.review;
  const label = ask.account_label ?? t("next.accounts.default");

  async function run(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    try { await action(); }
    catch { fail(offer ? "answer" : "review"); }
    finally { setBusy(false); }
  }
  async function reload() {
    try {
      useAccounts.getState().set(await api.accountsList());
      fail(undefined);
    } catch { fail("reload"); }
  }
  const confirmSwitch = (approve: boolean) => run(async () => {
    const result = await api.accountSwitchConfirm(ask.id, approve);
    if (!result) return close();
    setOffer(result);
    await reload();
  });
  const answer = (ids: string[]) => run(async () => {
    await api.accountSwitchAnswer(ask.id, ids, false);
    if (failure === "reload") await reload();
    close();
  });
  const retry = () => run(async () => {
    await useAccounts.getState().select(request.provider, request.target_id);
    close();
  });
  function cancel() {
    if (failure === "answer" || failure === "review") return close();
    if (offer) return answer([]);
    return confirmSwitch(false);
  }
  return <Modal size="list" title={t(offer ? "next.accounts.reopen" : "next.accounts.review")}
    onClose={cancel} closeDisabled={busy} footer={<>
      <button disabled={busy} onClick={cancel}>{t(failure && failure !== "reload" ? "common.close" : offer ? "next.accounts.skip" : "next.accounts.cancel")}</button>
      {failure === "review" ? <button disabled={busy} onClick={retry}>{t("next.accounts.again")}</button>
        : failure === "reload" ? <button disabled={busy} onClick={() => run(reload)}>{t("next.frame.retry")}</button>
        : !failure && (offer
          ? <button className="account-primary" disabled={busy || !selected.length} onClick={() => answer(selected)}>{t("next.accounts.chosen")}</button>
          : <button className="btn-destructive" disabled={busy} onClick={() => confirmSwitch(true)}>{t("next.accounts.confirm")}</button>)}
    </>}>
    <div className="account-panel" aria-busy={busy}>
      <div className="account-name" title={label}>{t(`next.provider.${request.provider}`)} · {label}</div>
      {failure && <div role="alert">{t(failure === "review" ? "next.accounts.stopFailed"
        : failure === "reload" ? "accounts.loadFailed" : "next.accounts.answerFailed")}</div>}
      {!offer && <><p>{t("next.accounts.explain")}</p><strong>{t("next.accounts.affected")}</strong></>}
      {ask.sessions.map(item => <label className="account-line" key={item.session_id}>
        {offer && <input type="checkbox" disabled={busy || !!failure} checked={selected.includes(item.session_id)}
          onChange={event => setSelected(event.target.checked ? [...selected, item.session_id] : selected.filter(id => id !== item.session_id))} />}
        <span className="account-name" title={item.title}>{item.title}</span>
        {offer && <span>{t(item.resumes ? "next.accounts.resume" : "next.accounts.fresh")}</span>}
      </label>)}
    </div>
  </Modal>;
}
