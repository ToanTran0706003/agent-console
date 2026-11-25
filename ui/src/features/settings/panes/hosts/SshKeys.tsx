import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import type { Preflight } from "../../../../bindings/Preflight";
import type { SshKey } from "../../../../bindings/SshKey";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useHosts } from "../../../../state/hosts";
import { ErrorMessage } from "../../../../ui/ErrorState";
import { Icon } from "../../../../ui/Icon";
import { copy } from "../../../../ui/copy";
import { HostTerminal } from "../../../hosts/HostTerminal";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import { HostCheck } from "./index";
import "../../../hosts/host-panel.css";
import "@xterm/xterm/css/xterm.css";

const NAME = /^[a-z0-9-]{1,32}$/;
const PART = /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}$/;

/** One block of text the user pastes elsewhere, with its own Copy. */
function CopyBlock({ label, text }: { label: string; text: string }) {
  const t = useT();
  return <div className="prepare-row">
    <div className="prepare-row-title"><strong>{label}</strong>
      <button type="button" className="btn btn-ghost btn-sm" aria-label={t("ub25.copyThis", { what: label })}
        onClick={() => copy(text, t("ub25.copied", { what: label }))}><Icon name="copy" size={14} />{t("ub25.copy")}</button>
    </div>
    <pre className="prepare-command"><code>{text}</code></pre>
  </div>;
}

/** S-UB-14: one key with its texts, the one-time password install, the check and the two-press delete. */
function KeyCard({ sshKey, target: initialTarget, onDeleted }: { sshKey: SshKey; target: string; onDeleted: () => void }) {
  const api = useApi();
  const t = useT();
  const hosts = useHosts(s => s.hosts);
  const [target, setTarget] = useState(initialTarget);
  const [installing, setInstalling] = useState(false);
  const [armed, setArmed] = useState(false);
  const [checks, setChecks] = useState<Record<string, Preflight>>({});
  const [error, setError] = useState<string | DescribedError>("");
  const targetOk = /^([a-zA-Z0-9][a-zA-Z0-9._-]{0,63})@([a-zA-Z0-9][a-zA-Z0-9._-]{0,63})(?::[0-9]{1,5})?$/.test(target);
  const open = useCallback(
    (cols: number, rows: number, onData: (data: string) => void) => api.sshKeyInstallTerminal(target, sshKey.name, cols, rows, onData),
    // The target field is disabled while the terminal is open, so this stays stable for that terminal.
    [api, sshKey.name, target],
  );
  const end = useCallback(() => setInstalling(false), []);
  const failed = useCallback((e: unknown) => { setInstalling(false); setError(describeError(e)); }, []);
  const users = sshKey.used_by;
  return <div role="group" aria-label={sshKey.name} className="ssh-key">
    <SettingsRow label={sshKey.name} description={sshKey.fingerprint}
      hint={users.length ? t("ub25.usedBy", { names: users.join(", ") }) : t("ub25.unused")}>
      {armed
        ? <>
          <button type="button" className="btn btn-destructive btn-sm" onClick={() => {
            setArmed(false);
            void api.sshKeyDelete(sshKey.name).then(onDeleted, e => setError(describeError(e)));
          }}>{t("ub25.deleteArmed", { name: sshKey.name })}</button>
          <button type="button" className="btn btn-ghost btn-sm" autoFocus onClick={() => setArmed(false)}>{t("ub25.cancel")}</button>
        </>
        : <button type="button" className="btn btn-outline btn-sm" onClick={() => setArmed(true)}>{t("ub25.delete")}</button>}
    </SettingsRow>
    {armed && users.length > 0 && <p role="status" className="settings-description ssh-key-warning">
      {t("ub25.deleteUsers", { names: users.join(", ") })}
    </p>}
    <div className="ssh-key-texts">
      <CopyBlock label={t("ub25.publicKey")} text={sshKey.public_key} />
      <CopyBlock label={t("ub25.installCommand")} text={sshKey.install_command} />
      <CopyBlock label={t("ub25.configBlock")} text={sshKey.config_snippet} />
    </div>
    <SettingsRow label={t("ub25.target")} description={t("ub25.targetDescription")}>
      <input aria-label={t("ub25.target")} value={target} spellCheck={false} autoComplete="off" disabled={installing}
        aria-invalid={target !== "" && !targetOk} placeholder="user@host" onChange={e => setTarget(e.currentTarget.value.trim())} />
    </SettingsRow>
    <SettingsRow label={t("ub25.install")} description={t("ub25.installDescription")}>
      <button type="button" className="btn btn-outline btn-sm" disabled={installing || !targetOk}
        onClick={() => { setError(""); setInstalling(true); }}>{t("ub25.install")}</button>
    </SettingsRow>
    {installing && <section aria-label={t("ub25.install")} className="ssh-key-terminal">
      <p role="note">{t("ub25.notice")}</p>
      <HostTerminal hostId="local" open={open} onEnd={end} onError={failed} />
    </section>}
    {users.map(alias => {
      const host = hosts.find(h => h.kind === "ssh" && h.target === alias);
      return <SettingsRow key={alias} label={t("ub25.checkTitle", { alias })}
        description={host ? t("ub25.checkDescription") : t("ub25.addHostFirst", { alias })}>
        {checks[alias] && <HostCheck result={checks[alias]} />}
        {host && <button type="button" className="btn btn-outline btn-sm" aria-label={t("ub25.checkAlias", { alias })}
          onClick={() => void api.hostPreflight(host.id).then(r => setChecks(c => ({ ...c, [alias]: r })), e => setError(describeError(e)))}>
          {t("ub25.check")}</button>}
      </SettingsRow>;
    })}
    {error && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}
  </div>;
}

export function SshKeys() {
  const api = useApi();
  const t = useT();
  const [keys, setKeys] = useState<SshKey[]>([]);
  const [form, setForm] = useState({ name: "", alias: "", hostName: "", user: "" });
  const [targets, setTargets] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | DescribedError>("");
  const live = useRef(true);
  const reload = useCallback(() => api.sshKeyList().then(list => { if (live.current) setKeys(list); }, e => setError(describeError(e))), [api]);
  useEffect(() => { live.current = true; void reload(); return () => { live.current = false; }; }, [reload]);
  const nameBad = form.name !== "" && !NAME.test(form.name);
  const ready = NAME.test(form.name) && [form.alias, form.hostName, form.user].every(v => PART.test(v));
  function submit(e: FormEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    setBusy(true); setError("");
    void api.sshKeyCreate(form.name, form.alias, form.hostName, form.user).then(async key => {
      setTargets(m => ({ ...m, [key.name]: `${form.user}@${form.hostName}` }));
      setForm({ name: "", alias: "", hostName: "", user: "" });
      await reload();
    }, e => setError(describeError(e))).finally(() => setBusy(false));
  }
  const field = (k: keyof typeof form, label: string, description: string, extra?: { invalid?: boolean; error?: string }) =>
    <SettingsRow label={label} description={description} error={extra?.error}>
      <input aria-label={label} value={form[k]} spellCheck={false} autoComplete="off" disabled={busy}
        aria-invalid={extra?.invalid} onChange={e => { const v = e.currentTarget.value; setForm(f => ({ ...f, [k]: v })); }} />
    </SettingsRow>;
  return <div data-row="hosts.ssh-keys" data-settings-section="hosts.ssh-keys" data-settings-search-title={t("ub25.title")}>
  {keys.length > 0 && <SettingsGroup title={t("ub25.title")} description={t("ub25.description")}>
    {keys.map(key => <KeyCard key={key.name} sshKey={key} target={targets[key.name] ?? ""} onDeleted={() => void reload()} />)}
  </SettingsGroup>}
  <SettingsGroup title={t("ub25.createTitle")} description={keys.length ? undefined : t("ub25.description")}>
    <form onSubmit={submit} aria-label={t("ub25.create")}>
      <p className="settings-description ssh-key-warning">{t("ub25.risk")}</p>
      {field("name", t("ub25.name"), t("ub25.nameDescription"), { invalid: nameBad, error: nameBad ? t("ub25.nameRule") : undefined })}
      {field("alias", t("ub25.alias"), t("ub25.aliasDescription"))}
      {field("hostName", t("ub25.hostName"), t("ub25.hostNameDescription"))}
      {field("user", t("ub25.user"), t("ub25.userDescription"))}
      <div className="prepare-actions ssh-key-submit">
        <button type="submit" className="btn btn-primary btn-sm" disabled={busy || !ready}>{t("ub25.create")}</button>
      </div>
    </form>
    {error && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}
  </SettingsGroup>
  </div>;
}
