import { useEffect } from "react";
import { useApi } from "../../ipc/context";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { OnboardingDialog } from "../onboarding/OnboardingDialog";

export function AccountDialogs() {
  const api = useApi();
  const setupOpen = useAccounts(s => s.setupOpen);
  const firstRun = useSettings(s => s.settings?.onboarding_done === false);
  useEffect(() => { void useAccounts.getState().load().catch(e => console.error("could not read the accounts", e)); }, [api]);
  return firstRun || setupOpen ? <OnboardingDialog onClose={() => useAccounts.getState().closeSetup()} /> : null;
}
