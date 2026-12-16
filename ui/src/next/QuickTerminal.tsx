import { useCallback, useState } from "react";
import { HostTerminal } from "../features/hosts/HostTerminal";
import { useT } from "../i18n";
import "@xterm/xterm/css/xterm.css";

export function QuickTerminal({ hostId, close }: { hostId: string; close: () => void }) {
  const t = useT();
  const [failed, setFailed] = useState(false);
  const fail = useCallback(() => setFailed(true), []);
  return <>
    <HostTerminal hostId={hostId} onEnd={close} onError={fail} />
    {failed && <p role="alert">{t("next.machine.failed")}</p>}
  </>;
}
