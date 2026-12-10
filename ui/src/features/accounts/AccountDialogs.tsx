import { useEffect, useState } from "react";
import type { SwitchAsk } from "../../bindings/SwitchAsk";
import { t } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { flash } from "../../ui/flash";
import { OnboardingDialog } from "../onboarding/OnboardingDialog";
import { AccountSwitchDialog } from "./AccountSwitchDialog";

export function AccountDialogs() {
  const api = useApi();
  const setupOpen = useAccounts(s => s.setupOpen);
  const firstRun = useSettings(s => s.settings?.onboarding_done === false);
  const [ask, setAsk] = useState<SwitchAsk | null>(null);
  useEffect(() => { void useAccounts.getState().load().catch(e => console.error("could not read the accounts", e)); }, [api]);
  // S-AC-16: a newer switch's question replaces the open one
  useEffect(() => api.on("account-switch-ask", setAsk), [api]);
  const answer = (restart: string[], alwaysRestart: boolean) => {
    if (!ask) return;
    setAsk(null);
    // a question a newer switch replaced is refused: that switch asked again, or left nothing to restart
    void api.accountSwitchAnswer(ask.id, restart, alwaysRestart).catch(e => {
      if (describeError(e).code !== "not_found") flash(describeError(e));
    });
  };
  return <>
    {firstRun || setupOpen ? <OnboardingDialog onClose={() => useAccounts.getState().closeSetup()} /> : null}
    {ask && <AccountSwitchDialog key={ask.id} ask={ask} previous={previousAccounts(ask)} onAnswer={answer} />}
  </>;
}

/** The accounts the listed terminals were last launched on, as the session list has them. */
function previousAccounts(ask: SwitchAsk): string {
  const sessions = useSessions.getState().byId;
  const accounts = useAccounts.getState().list;
  const labels = ask.sessions.map(({ session_id }) => {
    const id = sessions[session_id]?.account_id ?? null;
    return id === null ? t("accounts.system") : accounts.find(a => a.id === id)?.label ?? t("accounts.system");
  });
  return [...new Set(labels)].join(", ");
}
