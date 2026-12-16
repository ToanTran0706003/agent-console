import { useEffect, useState } from "react";
import type { Host } from "../bindings/Host";
import { useApi } from "../ipc/context";
import { useT } from "../i18n";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { Modal } from "../ui/Modal";
import { AgentConsent, SshAddForm } from "./SshAddForm";
import { HostReadiness } from "./HostReadiness";
import "./Machines.css";

export function Machines({ close }: { close: () => void }) {
  const api = useApi();
  const t = useT();
  const { hosts, error, loading, load } = useHosts();
  const [selected, select] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [prepare, setPrepare] = useState(false);
  const [notice, setNotice] = useState("");
  const [detecting, setDetecting] = useState(false);
  const [failed, setFailed] = useState(false);
  const host = hosts.find(h => h.id === selected) ?? hosts[0];
  function choose(id?: string) {
    select(id);
    setPrepare(false);
    setNotice("");
    setAdding(false);
  }
  async function detect() {
    setDetecting(true);
    setFailed(false);
    try { await api.hostsDetect(); await load(api); }
    catch { setFailed(true); }
    finally { setDetecting(false); }
  }
  return <Modal variant="palette" title={t("next.machine.title")} onClose={close}
    onDismiss={() => adding ? setAdding(false) : close()} terminalKeys>
    <div className="machines machine-stack">
      <div className="machine-row"><h2>{t(adding ? "vm21.addSsh" : "next.machine.title")}</h2>
        <button onClick={close}>{t("common.close")}</button></div>
      {adding ? <SshAddForm onCancel={() => setAdding(false)} onOpen={(h, prep) => {
        if (!hosts.some(row => row.id === h.id)) {
          useHosts.setState(s => ({ hosts: s.hosts.filter(row => row.id !== h.id).concat(h) }));
          setNotice(t("sshAdd.saved", { name: h.name }));
        }
        select(h.id);
        setPrepare(prep);
        setAdding(false);
        void load(api).catch(() => {});
      }} /> : <>
        <div className="machine-row">
          <button disabled={detecting} aria-busy={detecting} onClick={() => void detect()}>{t("next.machine.detect")}</button>
          <button className="primary" onClick={() => { setNotice(""); setAdding(true); }}>{t("vm21.addSsh")}</button>
        </div>
        {loading && <p role="status">{t("next.frame.loading")}</p>}
        {(error || failed) && <p role="alert">{t("next.machine.failed")}<button onClick={() => void load(api).then(() => setFailed(false), () => {})}>{t("sshAdd.retry")}</button></p>}
        {!loading && !hosts.length && <p>{t("next.machine.empty")}</p>}
        {notice && <p role="status">{notice}</p>}
        <div className="machine-columns">
          <div className="machine-stack">
            {hosts.map(h => <button key={h.id} aria-label={h.name} title={h.name} aria-pressed={host?.id === h.id} onClick={() => choose(h.id)}>
              <span className="machine-name">{h.name}</span>
              {h.ssh_checked === false && <small>{t("sshAdd.notChecked")}</small>}
            </button>)}
            <Keys />
          </div>
          {host && <Details key={host.id} host={host} prepare={prepare} removed={() => choose()} />}
        </div>
      </>}
    </div>
  </Modal>;
}

function Keys() {
  const t = useT();
  const api = useApi();
  const [names, setNames] = useState<string[]>();
  const [failed, setFailed] = useState(false);
  async function list() {
    setFailed(false);
    try { setNames((await api.sshKeyList()).map(key => key.name)); }
    catch { setFailed(true); }
  }
  return <details onToggle={e => { if (e.currentTarget.open) void list(); }}>
    <summary>{t("next.machine.keys")}</summary>
    {failed ? <button onClick={() => void list()}>{t("sshAdd.retry")}</button> : !names ? t("next.frame.loading")
      : !names.length ? t("next.machine.noKeys") : names.map(name => <p className="machine-name" title={name} key={name}>{name}</p>)}
    <button disabled>{t("sshAdd.create")}</button><p>{t("next.machine.later")}</p>
  </details>;
}

function Details({ host, prepare, removed }: { host: Host; prepare: boolean; removed: () => void }) {
  const api = useApi();
  const t = useT();
  const projects = useProjects(s => s.projects);
  const repos = projects.flatMap(p => p.repos);
  const [root, setRoot] = useState(host.work_root ?? "");
  const [enabled, setEnabled] = useState(host.enabled);
  const [repo, setRepo] = useState("");
  const [path, setPath] = useState<string>();
  const [remember, setRemember] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const direct = host.kind === "ssh" && !host.target;
  useEffect(() => {
    if (!repo) return;
    let live = true;
    void api.hostRepoPath(host.id, repo).then(value => { if (live) setPath(value ?? ""); },
      () => { if (live) { setRepo(""); setError(t("next.machine.failed")); } });
    return () => { live = false; };
  }, [api, host.id, repo, t]);
  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    setSaved(false);
    try { await action(); }
    catch { setError(t("next.machine.failed")); }
    finally { setBusy(false); }
  }
  async function save() {
    const updated = await api.hostUpdate(host.id, { work_root: root.trim() || null, enabled });
    useHosts.setState(s => ({ hosts: s.hosts.map(h => h.id === host.id ? updated : h) }));
    if (repo && path !== undefined) await api.hostSetRepoPath(host.id, repo, path.trim() || null);
    setSaved(true);
  }
  return <div className="machine-stack" onChange={() => setSaved(false)}>
    <strong className="machine-name" title={host.name}>{host.name}</strong>
    {host.kind === "local" ? t("next.machine.local") : <>
      <p>{t("vm21.kind." + host.kind)}</p>
      <label><input type="checkbox" disabled={busy} checked={enabled} onChange={e => setEnabled(e.target.checked)} />{t("next.machine.enabled")}</label>
      <label>{t("vm21.workFolder")}<input disabled={busy} value={root} onChange={e => setRoot(e.target.value)} /></label>
      <label>{t("next.machine.repository")}<select disabled={busy} value={repo} onChange={e => { setRepo(e.target.value); setPath(undefined); }}>
        <option value="">{t("vm21.selectOption")}</option>
        {repos.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}
      </select></label>
      {repo && <label>{t("next.machine.path")}<input disabled={path === undefined || busy} value={path ?? ""} onChange={e => setPath(e.target.value)} /></label>}
      <button className="primary" disabled={busy || (!!repo && path === undefined)} aria-busy={busy} onClick={() => void run(save)}>{t("next.machine.save")}</button>
      {saved && <p role="status">{t("next.machine.saved")}</p>}
      {host.kind === "ssh" && <>
        <button disabled={busy || direct || !host.work_root || !host.enabled} onClick={() => void run(() => api.hostOpenVscode(host.id, host.work_root!))}>{t("next.machine.editor")}</button>
        {direct && <><p>{t("next.machine.directEditorUnavailable")}</p>
          <AgentConsent value={remember} change={setRemember} />
          <button disabled={busy} onClick={() => void run(async () => {
            const issue = await api.sshHostLoadKey(host.id, remember);
            setRemember(false);
            if (issue) setError(t("sshAdd.error." + issue));
          })}>{t("sshAdd.load")}</button></>}
      </>}
      {error && <p role="alert">{error}</p>}
      <HostReadiness key={String(host.enabled) + host.work_root} host={host} prepare={prepare} />
      {host.kind !== "wsl" && (confirm ? <div className="machine-row">
        <span>{t("next.machine.remove", { name: host.name })}</span>
        <button autoFocus onClick={() => setConfirm(false)}>{t("sshAdd.cancel")}</button>
        <button className="danger" disabled={busy} onClick={() => void run(async () => {
          await api.hostRemove(host.id);
          await useHosts.getState().load(api);
          removed();
        })}>{t("vm21.removeHost")}</button>
      </div> : <button className="danger" disabled={busy} onClick={() => setConfirm(true)}>{t("vm21.removeHost")}</button>)}
    </>}
  </div>;
}
