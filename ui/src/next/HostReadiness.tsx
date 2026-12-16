import { useEffect, useState } from "react";
import type { Host } from "../bindings/Host";
import type { Preflight } from "../bindings/Preflight";
import type { ProvisionReport } from "../bindings/ProvisionReport";
import { useApi } from "../ipc/context";
import { useT } from "../i18n";
import { QuickTerminal } from "./QuickTerminal";

const reasons: Record<string, string> = {
  no_work_root: "noWorkRoot", work_missing: "workMissing", no_git: "noGit", no_tmux: "noTmux",
  bad_output: "badOutput", timeout: "timeout", unreachable: "unreachable",
};

export function HostReadiness({ host, prepare }: { host: Host; prepare: boolean }) {
  const api = useApi();
  const t = useT();
  const [check, setCheck] = useState<Preflight>();
  const [report, setReport] = useState<ProvisionReport>();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [show, setShow] = useState(prepare);
  const eligible = host.enabled && !!host.work_root;
  const canPrepare = eligible && host.kind !== "docker";
  async function refresh(provision: boolean) {
    setBusy(true);
    setFailed(false);
    try {
      if (provision) setReport(await api.provisionCheck(host.id));
      else setCheck(await api.hostPreflight(host.id));
    } catch {
      if (provision) setReport(undefined);
      else setCheck(undefined);
      setFailed(true);
    } finally { setBusy(false); }
  }
  useEffect(() => {
    if (!show || !canPrepare) return;
    let live = true;
    queueMicrotask(() => { if (live) void refresh(true); });
    return () => { live = false; };
  }, [show, canPrepare]);
  return <div className="machine-stack">
    <strong>{t("vm21.preflight")}</strong>
    {!host.work_root ? <p>{t("vm21.failure.noWorkRoot")}</p> : !check ? <p>{t("next.machine.notChecked")}</p>
      : <p>{check.ok ? t("vm21.ready") : t("vm21.failure." + (reasons[check.reason ?? ""] ?? "unknown"))}</p>}
    {check?.reachable && (["claude", "codex"] as const).map(cli =>
      <div key={cli} className="machine-row">{t("next.provider." + cli)}
        <span>{t(!check[cli] ? "next.machine.missingTool" : check.signed_in[cli] == null ? "next.machine.unknown"
          : check.signed_in[cli] ? "next.machine.signedIn" : "next.machine.signInHere")}</span>
      </div>)}
    <div className="machine-row">
      <button disabled={busy || !eligible} aria-busy={busy} onClick={() => void refresh(false)}>{t("next.machine.refresh")}</button>
      <button disabled={busy || !canPrepare} onClick={() => show ? void refresh(true) : setShow(true)}>{t("next.machine.prepare")}</button>
    </div>
    {failed && <p role="alert">{t("next.machine.failed")}</p>}
    {show && <>
      {report?.items.map(item => <div className="machine-row" key={item.key}>{t("op14.item." + item.key)}
        <span>{t(item.state === "unknown" ? "op14.unknown" : "op14.state." + item.state)}</span></div>)}
      <p>{t("next.machine.later")}</p>
    </>}
    <QuickTerminal hostId={host.id} disabled={!eligible} />
  </div>;
}
