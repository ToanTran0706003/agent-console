import { useCallback, useState } from "react";
import { HostTerminal } from "../features/hosts/HostTerminal";
import { useT } from "../i18n";
import "@xterm/xterm/css/xterm.css";

export function QuickTerminal({ hostId, disabled }: { hostId: string; disabled: boolean }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [failed, setFailed] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  const fail = useCallback(() => setFailed(true), []);
  return <>
    <button disabled={disabled && !open} onClick={() => { setFailed(false); setOpen(!open); }}>
      {t(open ? "next.machine.closeShell" : "next.machine.quickShell")}
    </button>
    {open && <HostTerminal hostId={hostId} onEnd={close} onError={fail} />}
    {failed && <p role="alert">{t("next.machine.failed")}</p>}
  </>;
}
