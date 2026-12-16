import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { Host } from "../bindings/Host";
import type { Preflight } from "../bindings/Preflight";
import type { ProvisionReport } from "../bindings/ProvisionReport";
import { useApi } from "../ipc/context";
import { useT } from "../i18n";
import { HostSignIns } from "./HostSignIns";
import { QuickTerminal } from "./QuickTerminal";

const reasons: Record<string, string> = {
  no_work_root: "noWorkRoot", work_missing: "workMissing", no_git: "noGit", no_tmux: "noTmux",
  bad_output: "badOutput", timeout: "timeout", unreachable: "unreachable",
};

export function HostReadiness({ host, prepare, children, reportHealth, editorBusy, openEditor }: {
  host: Host; prepare: boolean; children: ReactNode; reportHealth: (state: string) => void;
  editorBusy: boolean; openEditor: () => void;
}) {
  const [shell, setShell] = useState(false);
  const close = useCallback(() => setShell(false), []);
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
      else {
        const value = await api.hostPreflight(host.id);
        setCheck(value);
        reportHealth(!value.reachable ? "offline" : value.ok && value.claude && value.codex &&
          value.signed_in.claude && value.signed_in.codex ? "ready" : "attention");
      }
    } catch {
      if (provision) setReport(undefined);
      else { setCheck(undefined); reportHealth("notChecked"); }
      setFailed(true);
    } finally { setBusy(false); }
  }
  useEffect(() => {
    if (!show || !canPrepare) return;
    let live = true;
    queueMicrotask(() => { if (live) void refresh(true); });
    return () => { live = false; };
  }, [show, canPrepare]);
  function prepareHost() {
    if (show) void refresh(true);
    else setShow(true);
  }
  return <>
    <header className="machine-head">
      <strong className="machine-name" title={host.name}>{host.name}</strong>
      <button className="primary" disabled={!eligible} onClick={() => setShell(!shell)}>
        {t(shell ? "next.machine.closeShell" : "next.machine.quickShell")}
      </button>
      {host.kind === "ssh" && <button disabled={editorBusy || !host.target || !eligible} onClick={openEditor}>{t("next.machine.editor")}</button>}
      <button disabled={busy || !eligible} aria-busy={busy} onClick={() => void refresh(false)}>{t("next.machine.refresh")}</button>
      <button disabled={busy || !canPrepare} onClick={prepareHost}>{t("next.machine.prepare")}</button>
    </header>
    {shell && <QuickTerminal hostId={host.id} close={close} />}
    {(host.kind === "ssh" || host.kind === "wsl") && <HostSignIns host={host} openShell={() => setShell(true)} />}
    {children}
    <strong>{t("vm21.preflight")}</strong>
    {!host.work_root ? <p>{t("vm21.failure.noWorkRoot")}</p> : !check ? <p>{t("next.machine.notChecked")}</p>
      : <p>{check.ok ? t("vm21.ready") : t("vm21.failure." + (reasons[check.reason ?? ""] ?? "unknown"))}</p>}
    {check?.reachable && (["claude", "codex"] as const).map(cli => {
      const signed = check[cli] && check.signed_in[cli];
      return <div key={cli} className="machine-cli">
        <span>{t("next.provider." + cli)}</span>
        <span data-health={signed ? "ready" : "attention"}>{t(!check[cli] ? "next.machine.missingTool" : signed == null ? "next.machine.unknown"
          : signed ? "next.machine.signedIn" : "next.machine.signInHere")}</span>
        {!check[cli] && canPrepare ? <button disabled={busy} onClick={prepareHost}>{t("op14.title")}</button>
          : check[cli] && !signed && !shell && <button onClick={() => setShell(true)}>{t("next.machine.quickShell")} · {t("next.provider." + cli)}</button>}
      </div>;
    })}
    {failed && <p role="alert">{t("next.machine.failed")}</p>}
    {show && <>
      {report?.items.map(item => <div className="machine-row" key={item.key}>{t("op14.item." + item.key)}
        <span>{t(item.state === "unknown" ? "op14.unknown" : "op14.state." + item.state)}</span></div>)}
      <p>{t("next.machine.later")}</p>
    </>}
  </>;
}
