import { Icon } from "../ui/Icon";
import { useEffect, useRef, useState } from "react";
import type { SshConfigHost } from "../bindings/SshConfigHost";
import type { Host } from "../bindings/Host";
import type { SshAction } from "../bindings/SshAction";
import type { SshCheck } from "../bindings/SshCheck";
import type { SshProblem } from "../bindings/SshProblem";
import { composing } from "../ui/hotkeys";
import { useApi } from "../ipc/context";
import { useT } from "../i18n";

export function SshAddForm({ onOpen, onCancel }: {
  onOpen: (host: Host, prepare: boolean) => void;
  onCancel: () => void;
}) {
  const api = useApi();
  const t = useT();
  const [config, setConfig] = useState(false);
  const [aliases, setAliases] = useState<SshConfigHost[]>();
  const [alias, setAlias] = useState("");
  const [address, setAddress] = useState("");
  const [port, setPort] = useState("22");
  const [user, setUser] = useState("");
  const [name, setName] = useState<string>();
  const display = name ?? (user && address ? user + "@" + address : "");
  const [path, setPath] = useState("");
  const file = path.split(/[\\/]/).pop() ?? "";
  const [remember, setRemember] = useState(false);
  const [result, setResult] = useState<SshCheck>();
  const [problem, setProblem] = useState<SshProblem>();
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const generation = useRef(0);
  const owned = useRef<string | null>(null);
  const form = useRef<HTMLFormElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const add = useRef<HTMLButtonElement>(null);
  function release() {
    generation.current++;
    if (owned.current) void api.sshCheckCancel(owned.current).catch(() => setProblem("agent_cleanup_failed"));
    owned.current = null;
  }
  useEffect(() => release, [api]);
  function edit() {
    release();
    setResult(undefined);
    setProblem(undefined);
    setRemember(false);
    setBusy(false);
  }
  useEffect(() => {
    if (busy) return;
    if (result?.kind === "trust") cancel.current?.focus();
    if (result?.kind === "ready") add.current?.focus();
    if (!config && problem === "login") form.current?.querySelector<HTMLInputElement>("input[name=user]")?.focus();
  }, [result, problem, busy]);
  async function mode(value: boolean) {
    edit();
    setConfig(value);
    setAlias("");
    if (!value) return;
    const token = generation.current;
    setAliases(undefined);
    try {
      const rows = await api.sshConfigHosts();
      if (token === generation.current) setAliases(rows);
    } catch { if (token === generation.current) setProblem("alias_unresolved"); }
  }
  function choose(value: string) {
    edit();
    setAlias(value);
    const row = aliases?.find(a => a.alias === value);
    if (row?.route !== "direct" || !row.address || !row.user || !row.port) return;
    setAddress(row.address);
    setUser(row.user);
    setPort(String(row.port));
    setName(row.alias);
    setPath(row.key_path ?? "");
    setConfig(false);
  }
  async function pick() {
    const token = generation.current;
    try {
      const paths = await api.pickFiles();
      if (token !== generation.current || !paths.length) return;
      edit();
      const key = paths.length === 1 ? paths[0] ?? "" : "";
      setPath(key);
      if (!key || /\.pub$/i.test(key)) setProblem("key_invalid");
      else if (/\.ppk$/i.test(key)) setProblem("ppk");
      else if (/\.(zip|rar|7z|tar|gz|tgz|bz2|xz)$/i.test(key)) setProblem("archive");
    } catch { if (token === generation.current) setProblem("key_invalid"); }
  }
  async function check(action?: SshAction, prepare = false) {
    if (busy || problem === "changed" || (!action && result && !problem)) return;
    if (!action) {
      const invalid = config ? !alias && "alias" : !address.trim() ? "address"
        : !/^\d+$/.test(port) || +port < 1 || +port > 65535 ? "port"
        : !/^[a-z0-9_][a-z0-9_.-]{0,63}$/i.test(user) ? "user"
        : !display.trim() || display.length > 80 ? "name"
        : !path || /\.(pub|ppk|zip|rar|7z|tar|gz|tgz|bz2|xz)$/i.test(path) ? "key" : "";
      if (invalid) {
        if (invalid !== "key" || !problem) setProblem("invalid");
        form.current?.querySelector<HTMLElement>("[name=" + invalid + "]")?.focus();
        return;
      }
      edit();
    }
    const token = generation.current;
    const save = action === "save" || action === "save_route";
    setSaving(save);
    setBusy(true);
    setProblem(undefined);
    try {
      let next = action ? await api.sshCheckStep(owned.current!, action, action === "load_key" && remember)
        : await api.sshCheckStart(config ? { kind: "alias", alias }
          : { kind: "direct", user, address, port: Number(port), name: display, key_path: path });
      let first = !action;
      while (true) {
        if (generation.current !== token) {
          if (first && "id" in next && next.id) await api.sshCheckCancel(next.id);
          return;
        }
        first = false;
        owned.current = "id" in next ? next.id : null;
        setResult(next);
        if (next.kind === "saved") onOpen(next.host, prepare);
        if (next.kind === "failed") setProblem(next.problem);
        if (next.kind !== "next") break;
        next = await api.sshCheckStep(next.id, "advance", false);
      }
    } catch {
      if (generation.current === token) setProblem(save ? "save_failed" : "unavailable");
    } finally {
      if (generation.current === token) { setBusy(false); setSaving(false); }
    }
  }
  const ready = result?.kind === "ready" ? result.facts : null;
  return <form ref={form} className="machine-stack" onKeyDown={e => { if (e.key === "Enter" && composing(e)) e.preventDefault(); }}
    onSubmit={event => { event.preventDefault(); void check(); }}>
    <div className="machine-method" role="tablist" aria-label={t("next.machine.method")}
      onKeyDown={event => {
        if (!["ArrowLeft","ArrowRight","Home","End"].includes(event.key)) return;
        event.preventDefault();
        const next = event.key === "Home" ? false : event.key === "End" ? true : !config;
        event.currentTarget.querySelectorAll("button")[Number(next)]?.focus();
        if (next !== config) void mode(next);
      }}>
      {[false,true].map(value => <button key={String(value)} type="button" role="tab" disabled={saving}
        aria-selected={config === value} tabIndex={config === value ? 0 : -1}
        onClick={() => { if (config !== value) void mode(value); }}>{t(value ? "sshAdd.config" : "sshAdd.direct")}</button>)}
    </div>
    {config ? aliases ? aliases.length ?
      <><label>{t("vm21.sshAlias")}<select name="alias" disabled={saving} value={alias} onChange={e => choose(e.target.value)}>
        <option value="">{t("vm21.selectOption")}</option>{aliases.map(a => <option key={a.alias} value={a.alias}
          disabled={a.added || !["configured", "direct"].includes(a.route)}>{a.alias}{a.added && " · " + t("next.scan.added")}</option>)}
      </select></label>
      {(["exec", "included_proxy", "unresolved"] as const).map(reason => aliases.some(a => a.route === reason) &&
        <p key={reason}>{t("next.scan." + reason)}</p>)}</> : <p>{t("next.scan.noHosts")}</p> : !problem && <p role="status">{t("sshAdd.loading")}</p>
      : <>
        {alias && <p className="machine-name" title={alias}>{alias} · {user}@{address}:{port}</p>}
        <div className="machine-fields">
          {([["address", address, setAddress], ["port", port, setPort], ["user", user, setUser], ["name", display, setName]] as const).map(([id, value, set]) =>
            <label key={id}>{t("sshAdd." + id)}<input autoComplete="off" name={id} disabled={saving} value={value}
              onChange={e => { edit(); set(e.target.value); }} /></label>)}
        </div>
        <div className="machine-key"><button name="key" type="button" disabled={saving} onClick={() => void pick()}>{t("sshAdd.pick")}</button>
          <input readOnly aria-label={t("next.machine.keyPath")} value={path} title={path} dir="rtl" /></div>
        <p>{t("sshAdd.keyHelp")}</p>
      </>}
    <div aria-live="polite">
      {result?.kind === "next" && t("sshAdd.step." + result.step, { port })}
      {result?.kind === "trust" && <><p>{t("sshAdd.trust", { endpoint: result.address + ":" + result.port })}</p>
        <code>{result.algorithm} {result.fingerprint}</code></>}
      {result?.kind === "needs_agent" && <AgentConsent value={remember} change={setRemember} />}
      {result?.kind === "configured_route" && <><strong>{t("sshAdd.notChecked")}</strong><p>{t("next.machine.route")}</p></>}
      {result?.kind === "existing" && t("sshAdd.duplicate")}
      {ready && <><p>{t("sshAdd.facts", { os: ready.os, cpu: ready.cpu, ram: ready.ram_mib, disk: ready.disk_free_mib })}</p>
        {(["tmux","claude","codex"] as const).map((k,i) => <p key={k}>{t(ready[k] ? "sshAdd.present" : "sshAdd.missing", { tool: ["tmux","Claude","Codex"][i]! })}</p>)}</>}
    </div>
    {problem === "changed" ? <div role="alert" className="machine-security">
      <Icon name="shield-alert" size={16} /><div><strong>{t("next.machine.changed")}</strong><p>{t("sshAdd.error.changed")}</p></div>
    </div> : problem && <div role="alert">{t("sshAdd.error." + problem)}{problem === "permissions" && <p>{t("sshAdd.aclHelp", { file })}</p>}</div>}
    <div className="machine-row machine-actions">
      <button ref={cancel} type="button" disabled={saving} onClick={onCancel}>{t("sshAdd.cancel")}</button>
      {problem === "changed" ? <button type="button" onClick={edit}>{t("sshAdd.back")}</button>
        : problem && config && !aliases ? <button type="button" onClick={() => void mode(true)}>{t("sshAdd.retry")}</button>
        : !result || problem ? <button className="primary" disabled={busy || (config && !alias)} aria-busy={busy}>{t(problem ? "sshAdd.retry" : "sshAdd.check")}</button>
        : result.kind === "existing" ? <button type="button" onClick={() => onOpen(result.host, false)}>{t("sshAdd.open", { name: result.host.name })}</button>
        : result.kind === "ready" ? <>
          <button type="button" disabled={busy} onClick={edit}>{t("sshAdd.edit")}</button>
          <button type="button" disabled={busy} onClick={() => void check("save", true)}>{t("sshAdd.prepare")}</button>
          <button className="primary" ref={add} type="button" disabled={busy} onClick={() => void check("save")}>{t("sshAdd.add")}</button>
        </> : result.kind === "trust" || result.kind === "configured_route" || result.kind === "needs_agent" ?
          <button className="primary" type="button" disabled={busy} aria-busy={busy}
            onClick={() => void check(result.kind === "trust" ? "confirm" : result.kind === "needs_agent" ? "load_key" : "save_route")}>
            {t(result.kind === "trust" ? "sshAdd.confirm" : result.kind === "needs_agent" ? "sshAdd.load" : "sshAdd.addRoute")}</button> : null}
    </div>
  </form>;
}

export function AgentConsent({ value, change }: { value: boolean; change: (v: boolean) => void }) {
  const t = useT();
  return <><p>{t("sshAdd.agentHelp")}</p><label><input type="checkbox" checked={value} onChange={e => change(e.target.checked)} />{t("sshAdd.remember")}</label></>;
}
