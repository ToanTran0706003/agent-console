import { Icon } from "../ui/Icon";
import { useEffect, useState } from "react";
import type { Host } from "../bindings/Host";
import type { Repo } from "../bindings/Repo";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useT } from "../i18n";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { ErrorMessage } from "../ui/ErrorState";
import { Modal } from "../ui/Modal";
import { AgentConsent, SshAddForm } from "./SshAddForm";
import { HostReadiness } from "./HostReadiness";
import { ConfirmRepoLocation, RepoRemovalButton, validRepoPath } from "./RepoMapping";
import "./Machines.css";

export function Machines({ close }: { close: () => void }) {
  const api = useApi();
  const t = useT();
  const { hosts, error, loading, load } = useHosts();
  const [query, setQuery] = useState("");
  const [health, setHealth] = useState(new Map<string, string>());
  const rows = hosts.filter(h => h.name.toLowerCase().includes(query.trim().toLowerCase()));
  const [selected, select] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [prepare, setPrepare] = useState(false);
  const [notice, setNotice] = useState("");
  const [detecting, setDetecting] = useState(false);
  const [failed, setFailed] = useState(false);
  const host = rows.find(h => h.id === selected) ?? rows[0];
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
        {!adding && <button className="primary" onClick={() => { setNotice(""); setAdding(true); }}>{t("vm21.addSsh")}</button>}
        <button onClick={close}>{t("common.close")}</button></div>
      {adding ? <SshAddForm onCancel={() => setAdding(false)} onOpen={(h, prep) => {
        if (!hosts.some(row => row.id === h.id)) {
          useHosts.setState(s => ({ hosts: s.hosts.filter(row => row.id !== h.id).concat(h) }));
          setNotice(t("sshAdd.saved", { name: h.name }));
        }
        setQuery("");
        select(h.id);
        setPrepare(prep);
        setAdding(false);
        void load(api).catch(() => {});
      }} /> : <>

        {loading && <p role="status">{t("next.frame.loading")}</p>}
        {(error || failed) && <p role="alert">{t("next.machine.failed")}<button onClick={() => void load(api).then(() => setFailed(false), () => {})}>{t("sshAdd.retry")}</button></p>}
        {!loading && !rows.length && <p>{t("next.machine.empty")}</p>}
        {notice && <p role="status">{notice}</p>}
        <div className="machine-columns">
          <div className="machine-stack machine-list">
            <input type="search" aria-label={t("next.machine.search")} placeholder={t("next.machine.search")}
              value={query} onChange={e => setQuery(e.target.value)} />
            {rows.map(h => {
              const status = !h.enabled ? "offline" : health.get(h.id) ?? (h.kind !== "local" && !h.work_root ? "attention" : "notChecked");
              const label = t(status === "ready" ? "vm21.ready" : "next.machine." + status);
              return <button key={h.id} aria-label={h.name} title={h.name} aria-pressed={host?.id === h.id} onClick={() => choose(h.id)}>
                <span title={t(h.kind === "local" ? "next.machine.local" : "vm21.kind." + h.kind)}>
                  <Icon name={h.kind === "local" ? "monitor" : h.kind === "wsl" ? "terminal" : "server"} size={14} />
                </span>
                <span className="machine-name">{h.name}</span>
                {h.ssh_checked === false && <small>{t("sshAdd.notChecked")}</small>}
                <span role="img" title={label} aria-label={label} data-health={status} />
              </button>;
            })}
            <button disabled={detecting} aria-busy={detecting} onClick={() => void detect()}>{t("next.machine.detect")}</button>
            <Keys />
          </div>
          {host && <Details key={host.id} host={host} prepare={prepare} report={state => setHealth(old => new Map(old).set(host.id, state))} removed={() => choose()} />}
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

function Details({ host, prepare, removed, report }: { report: (state: string) => void; host: Host; prepare: boolean; removed: () => void }) {
  const api = useApi();
  const t = useT();
  const projects = useProjects(s => s.projects);
  const hosts = useHosts(s => s.hosts);
  const repos = projects.flatMap(p => p.repos);
  const [root, setRoot] = useState(host.work_root ?? "");
  const [enabled, setEnabled] = useState(host.enabled);
  const [repo, setRepo] = useState("");
  const selectedRepo = repos.find(item => item.id === repo);
  const repoId = selectedRepo?.id;
  const [path, setPath] = useState<string>();
  const [savedPath, setSavedPath] = useState<string>();
  const [pathError, setPathError] = useState<DescribedError>();
  const [pathRead, reloadPath] = useState(0);
  const [copyRead, reloadCopies] = useState(0);
  const [otherCopies, setOtherCopies] = useState<{ repo: Repo; hosts: Host[]; state: "exists" | "last" | "failed" }>();
  const [unlinking, askUnlink] = useState(false);
  const [remember, setRemember] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const direct = host.kind === "ssh" && !host.target;
  useEffect(() => {
    if (!repoId) return;
    let live = true;
    setPath(undefined);
    setSavedPath(undefined);
    setPathError(undefined);
    void api.hostRepoPath(host.id, repoId).then(value => {
      if (live) { setPath(value ?? ""); setSavedPath(value ?? ""); }
    }, cause => { if (live) setPathError(describeError(cause)); });
    return () => { live = false; };
  }, [api, host.id, repoId, pathRead]);
  useEffect(() => {
    if (!selectedRepo || selectedRepo.path || !savedPath) return;
    let live = true;
    const reads = hosts.filter(item => item.kind !== "local" && item.id !== host.id)
      .map(item => api.hostRepoPath(item.id, selectedRepo.id));
    void Promise.allSettled(reads).then(results => {
      if (!live) return;
      const exists = results.some(result => result.status === "fulfilled" && !!result.value);
      const failed = results.some(result => result.status === "rejected");
      setOtherCopies({ repo: selectedRepo, hosts, state: exists ? "exists" : failed ? "failed" : "last" });
    });
    return () => { live = false; };
  }, [api, copyRead, host.id, hosts, savedPath, selectedRepo]);
  const other = otherCopies && otherCopies.repo === selectedRepo && otherCopies.hosts === hosts
    ? otherCopies.state : undefined;
  const unlinkReason = selectedRepo?.path || other === "exists" ? undefined : t(
    other === "last" ? "error.code.last_location" : other === "failed" ? "next.frame.failed" : "next.frame.loading"
  );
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
    report(updated.work_root ? "notChecked" : "attention");
    setSaved(true);
  }
  async function savePath() {
    if (!repoId || busy || !path || !validRepoPath(path.trim())) return;
    setBusy(true);
    setPathError(undefined);
    try {
      await api.hostSetRepoPath(host.id, repoId, path.trim());
      reloadPath(value => value + 1);
    } catch (cause) { setPathError(describeError(cause)); }
    finally { setBusy(false); }
  }
  return <div className="machine-stack" onChange={() => setSaved(false)}>
    {host.kind === "local" ? <><strong className="machine-name" title={host.name}>{host.name}</strong>{t("next.machine.local")}</> : <>
      <HostReadiness key={String(host.enabled) + host.work_root} host={host} prepare={prepare} reportHealth={report}
        editorBusy={busy} openEditor={() => void run(() => api.hostOpenVscode(host.id, host.work_root!))}>
      <p>{t("vm21.kind." + host.kind)}</p>
      <label><input type="checkbox" disabled={busy} checked={enabled} onChange={e => setEnabled(e.target.checked)} />{t("next.machine.enabled")}</label>
      <label>{t("vm21.workFolder")}<input disabled={busy} value={root} onChange={e => setRoot(e.target.value)} /></label>
      <button className="primary machine-save" disabled={busy} aria-busy={busy} onClick={() => void run(save)}>{t("next.machine.save")}</button>
      {saved && <p role="status">{t("next.machine.saved")}</p>}
      <label>{t("next.machine.repository")}<select disabled={busy} value={repoId ?? ""} onChange={e => {
        setPath(undefined);
        setSavedPath(undefined);
        setOtherCopies(undefined);
        setRepo(e.target.value);
      }}>
        <option value="">{t("vm21.selectOption")}</option>
        {repos.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}
      </select></label>
      {selectedRepo && <>
        <label>{t("next.machine.path")}<input disabled={path === undefined || busy || !host.enabled} value={path ?? ""} onChange={e => setPath(e.target.value)} /></label>
        {path === undefined && !pathError && <p role="status">{t("next.frame.loading")}</p>}
        {pathError && <div role="alert"><ErrorMessage error={pathError} />
          {path === undefined && <button onClick={() => reloadPath(value => value + 1)}>{t("next.frame.retry")}</button>}
        </div>}
        <div className="machine-row machine-actions">
          {savedPath && <RepoRemovalButton kind="unlinkCopy" disabled={busy} reason={unlinkReason} onClick={() => askUnlink(true)} />}
          {savedPath && !selectedRepo.path && other === "failed" && <button onClick={() => {
            setOtherCopies(undefined);
            reloadCopies(value => value + 1);
          }}>{t("next.frame.retry")}</button>}
          <button className="primary" disabled={busy || !host.enabled || !path || path.trim() === savedPath || !validRepoPath(path.trim())}
            aria-busy={busy} onClick={() => void savePath()}>{t(savedPath ? "common.save" : "next.projects.mapCopy")}</button>
        </div>
      </>}
      {selectedRepo && savedPath && unlinking && <ConfirmRepoLocation kind="unlinkCopy" name={selectedRepo.name}
        locations={[{ machine: host.name, path: savedPath }]} cancel={() => askUnlink(false)} change={async () => {
          await api.hostSetRepoPath(host.id, selectedRepo.id, null);
          askUnlink(false);
          reloadPath(value => value + 1);
        }} />}
      {direct && <><p>{t("next.machine.directEditorUnavailable")}</p>
          <AgentConsent value={remember} change={setRemember} />
          <button disabled={busy} onClick={() => void run(async () => {
            const issue = await api.sshHostLoadKey(host.id, remember);
            setRemember(false);
            if (issue) setError(t("sshAdd.error." + issue));
          })}>{t("sshAdd.load")}</button></>}
      {error && <p role="alert">{error}</p>}
      </HostReadiness>
      {host.kind !== "wsl" && <div className="machine-danger">{confirm ? <div className="machine-row">
        <span>{t("next.machine.remove", { name: host.name })}</span>
        <button autoFocus onClick={() => setConfirm(false)}>{t("sshAdd.cancel")}</button>
        <button className="danger" disabled={busy} onClick={() => void run(async () => {
          await api.hostRemove(host.id);
          await useHosts.getState().load(api);
          removed();
        })}>{t("vm21.removeHost")}</button>
      </div> : <button className="danger" disabled={busy} onClick={() => setConfirm(true)}>{t("vm21.removeHost")}</button>}</div>}
    </>}
  </div>;
}
