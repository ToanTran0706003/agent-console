import { useState } from "react";
import type { SwitchAsk } from "../../bindings/SwitchAsk";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import "./accounts.css";

/**
 * "Switched to <account>" (S-AC-16), as the reference app's account switch prompt: the running Claude terminals still on
 * `previous`, all ticked, listed when there are two or more. Closing it keeps them as they are.
 */
export function AccountSwitchDialog({ ask, previous, onAnswer }: {
  ask: SwitchAsk;
  /** The account (or accounts) the listed terminals still use. */
  previous: string;
  onAnswer: (restart: string[], alwaysRestart: boolean) => void;
}) {
  const t = useT();
  const [dontAsk, setDontAsk] = useState(false);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(() => new Set(ask.sessions.map(s => s.session_id)));
  const account = ask.account_label ?? t("accounts.system");
  const many = ask.sessions.length > 1;
  const chosen = ask.sessions.map(s => s.session_id).filter(id => ticked.has(id));
  // one or many by wording, not by plural rules: Vietnamese has no singular form, but its sentence changes too
  const body = t(many ? "accounts.switch.body" : ask.sessions[0]?.resumes === false ? "accounts.switch.bodyFresh" : "accounts.switch.bodyOne", { previous, account });
  const keep = () => onAnswer([], dontAsk);
  const toggle = (id: string, on: boolean) => setTicked(current => {
    const next = new Set(current);
    if (on) next.add(id); else next.delete(id);
    return next;
  });
  return <Modal title={t("accounts.switch.title", { account })} description={body} size="confirm" width={many ? 512 : 448} onClose={keep} footer={<>
    <button type="button" className="btn btn-outline account-switch-keep" onClick={keep}>{t("accounts.switch.keep")}</button>
    <button type="button" className="btn btn-default" autoFocus disabled={!chosen.length} onClick={() => onAnswer(chosen, dontAsk)}>
      <Icon name="refresh" size={14} />
      {chosen.length <= 1 ? t("accounts.switch.restartOne") : t("accounts.switch.restartCount", { count: chosen.length })}
    </button>
  </>}>
    {many && <ul className="account-switch-list" aria-label={t("accounts.switch.list")}>
      {ask.sessions.map(s => <li key={s.session_id}>
        <label className="account-switch-row">
          <input type="checkbox" className="checkbox" checked={ticked.has(s.session_id)} onChange={e => toggle(s.session_id, e.target.checked)} />
          <Icon name="claude" size={12} />
          <span className="account-switch-title" title={s.title}>{s.title}</span>
          {!s.resumes && <span className="account-switch-note">{t("accounts.switch.fresh")}</span>}
        </label>
      </li>)}
    </ul>}
    <label className="account-switch-again">
      <input type="checkbox" className="checkbox" checked={dontAsk} onChange={e => setDontAsk(e.target.checked)} />
      <span>
        <span className="account-switch-again-label">{t("accounts.switch.dontAsk")}</span>
        <span className="account-switch-again-hint">{t("accounts.switch.dontAskHint")}</span>
      </span>
    </label>
  </Modal>;
}
