import { useEffect } from "react";
import { useApi } from "../../ipc/context";
import { useAccounts } from "../../state/accounts";
import { useSettings } from "../../state/settings";
import { OnboardingDialog } from "../onboarding/OnboardingDialog";
import { AccountPickerDialog } from "./AccountPickerDialog";
import { AddLoginDialog } from "./AddLoginDialog";
import { LoginDialog } from "./LoginDialog";

/**
 * Where the accounts dialogs open from anywhere (a Settings row, the status bar, the palette, a session menu): they are
 * set in the store, and this, mounted once in the window, shows them. The welcome flow shows on a first run (the saved flag
 * is off, S-OB-1) or when it is asked for again, and a sign-in or the other dialogs open over it. It also reads the
 * accounts once, so the menus and the palette have them.
 */
export function AccountDialogs() {
  const api = useApi();
  const dialog = useAccounts(s => s.dialog);
  const setupOpen = useAccounts(s => s.setupOpen);
  // `undefined` until the settings are read: a missing flag is not a first run
  const firstRun = useSettings(s => s.settings?.onboarding_done === false);
  const close = () => useAccounts.getState().closeDialog();

  useEffect(() => {
    useAccounts.getState().load().catch(e => console.error("could not read the accounts", e));
  }, [api]);

  return (
    <>
      {firstRun || setupOpen ? <OnboardingDialog onClose={() => useAccounts.getState().closeSetup()} /> : null}
      {dialog?.kind === "login" ? (
        <LoginDialog key={`${dialog.provider}|${dialog.configDir}`} provider={dialog.provider} configDir={dialog.configDir} label={dialog.label} onClose={close} />
      ) : null}
      {dialog?.kind === "add" ? <AddLoginDialog onClose={close} /> : null}
      {dialog?.kind === "pick" ? <AccountPickerDialog provider={dialog.provider} sessionId={dialog.sessionId} onClose={close} /> : null}
    </>
  );
}
