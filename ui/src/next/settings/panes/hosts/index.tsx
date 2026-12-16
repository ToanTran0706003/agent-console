import { ErrorMessage } from "../../../../ui/ErrorState";
import { useEffect, useRef, useState } from "react";
import type { Host } from "../../../../bindings/Host";
import type { HostInfo } from "../../../../bindings/HostInfo";
import type { Preflight } from "../../../../bindings/Preflight";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useHosts } from "../../../../state/hosts";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import type { SectionProps } from "../../../../features/settings/controls";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";
import { HostPanel, type HostTab } from "../../../../features/hosts/HostPanel";
import { WatchdogRules } from "../../../../features/hosts/Watchdog";
import { useSettingsWriteError } from "../../saveSettings";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";

type AddKind = "ssh" | "docker";
type Run = (action: () => Promise<void>, onError?: (error: unknown) => string | DescribedError) => void;

const failureKeys = {
  no_work_root: "vm21.failure.noWorkRoot",
  timeout: "vm21.failure.timeout",
  unreachable: "vm21.failure.unreachable",
  bad_output: "vm21.failure.badOutput",
  work_missing: "vm21.failure.workMissing",
  no_git: "vm21.failure.noGit",
  no_tmux: "vm21.failure.noTmux",
  claude_not_signed_in: "vm21.failure.claudeNotSignedIn",
  codex_not_signed_in: "vm21.failure.codexNotSignedIn",
  claude_sign_in_unknown: "vm21.failure.claudeSignInUnknown",
  codex_sign_in_unknown: "vm21.failure.codexSignInUnknown",
} as const;

export function HostCheck({ result }: { result: Preflight }) {
  const t = useT();
  const reason = result.reason;
  const failure = reason && Object.hasOwn(failureKeys, reason)
    ? failureKeys[reason as keyof typeof failureKeys] : "vm21.failure.unknown";
  const tools = [["Git", result.git], ["Claude", result.claude], ["Codex", result.codex], ["tmux", result.tmux]] as const;
  return <div role="status">
    <strong>{t(result.ok ? "vm21.ready" : failure)}</strong>
    {result.reachable && <div className="settings-description">
      {tools.map(([tool, version]) => <div key={tool}>{t("vm21.toolVersion", { tool, version: version ?? t("vm21.missing") })}</div>)}
      {result.free_disk_gb !== null && t("vm21.freeDisk", { free: result.free_disk_gb })}
    </div>}
  </div>;
}

function HostSettings({ host, busy, run }: { host: Host; busy: boolean; run: Run }) {
  const api = useApi();
  const t = useT();
  const [folder, setFolder] = useState(host.work_root ?? "");
  const [folderError, setFolderError] = useState("");
  const [check, setCheck] = useState<Preflight>();
  useEffect(() => { setFolder(host.work_root ?? ""); setFolderError(""); }, [host.work_root]);
  useEffect(() => { setCheck(undefined); }, [host.work_root, host.enabled]);

  function replaceHost(updated: Host) {
    useHosts.setState(state => ({ hosts: state.hosts.map(item => item.id === updated.id ? updated : item) }));
  }
  if (host.kind === "local") return <SettingsRow label={host.name} description={t("settings.hosts.localDescription")}>
    <label><input type="checkbox" className="checkbox" checked disabled /> {t("settings.hosts.enabled")}</label>
  </SettingsRow>;

  const folderChanged = folder !== (host.work_root ?? "");
  function saveFolder() {
    if (busy) return;
    const valid = !folder || folder.startsWith("/") && new TextEncoder().encode(folder).length <= 4096
      && !/[\x00-\x1f\x7f-\x9f]/.test(folder) && !folder.split("/").includes("..")
      && folder.split("/").some(part => part !== "" && part !== ".");
    setFolderError(valid ? "" : t("settings.look17.invalidFolder"));
    if (valid && folderChanged) run(async () => {
      replaceHost(await api.hostUpdate(host.id, { work_root: folder || null }));
    });
  }
  return <div role="group" aria-label={host.name}>
    <SettingsRow label={host.name} description={t(`vm21.kind.${host.kind}`)} hint={host.kind === "wsl" ? t("vm21.experimental") : undefined}>
      <label><input type="checkbox" className="checkbox" checked={host.enabled} disabled={busy} onChange={e => {
        const enabled = e.currentTarget.checked;
        run(async () => replaceHost(await api.hostUpdate(host.id, { enabled })));
      }} /> {t("settings.hosts.enabled")}</label>
    </SettingsRow>
    <form onSubmit={e => {
      e.preventDefault();
      saveFolder();
    }}>
      <SettingsRow label={t("vm21.workFolder")} description={t("vm21.workFolderDescription")} error={folderError}>
        <input aria-label={t("vm21.workFolder")} value={folder} readOnly={busy} aria-busy={busy} onBlur={saveFolder} onChange={e => { if (!busy) { setFolder(e.currentTarget.value); setFolderError(""); } }} />
      </SettingsRow>
    </form>
    <SettingsRow label={t("vm21.preflight")} description={t("vm21.preflightDescription")}>
      {check && <HostCheck result={check} />}
      <button type="button" className="btn btn-outline btn-sm" disabled={busy}
        onClick={() => run(async () => { setCheck(await api.hostPreflight(host.id)); })}>{t("vm21.checkHost")}</button>
      <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => run(async () => {
        await api.hostRemove(host.id);
        useHosts.setState(state => ({ hosts: state.hosts.filter(item => item.id !== host.id) }));
      })}>{t("vm21.removeHost")}</button>
    </SettingsRow>
  </div>;
}

export function HostsSection({ visible }: SectionProps) {
  const api = useApi();
  const t = useT();
  const hosts = useHosts(state => state.hosts);
  const writeError = useSettingsWriteError();
  const [hostsOps, setHostsOps] = useSettingsBlock("hosts_ops");
  const [error, setError] = useState<string | DescribedError>("");
  const [busy, setBusy] = useState(false);
  const active = useRef(false);
  const [picker, setPicker] = useState<{ kind: AddKind; targets: string[] }>();
  const [target, setTarget] = useState("");
  const [panel, setPanel] = useState<HostTab | null>(null);
  const [localInfo, setLocalInfo] = useState<HostInfo | null>(null);
  const local = hosts.find(host => host.kind === "local");
  const hasWsl = hosts.some(host => host.kind === "wsl") || !!localInfo?.wsl_version;
  useEffect(() => {
    let live = true;
    api.hostsList().then(h => { if (live) useHosts.setState({ hosts: h }); }, e => { if (live) setError(describeError(e)); });
    api.hostInfo("local").then(info => { if (live) setLocalInfo(info); }, e => { if (live) setError(describeError(e)); });
    return () => { live = false; };
  }, [api]);

  const run: Run = (action, onError = describeError) => {
    if (active.current) return;
    active.current = true;
    setBusy(true);
    setError("");
    void action().catch(e => setError(onError(e))).finally(() => { active.current = false; setBusy(false); });
  };
  const pick = (kind: AddKind) => run(async () => {
    const candidates = kind === "ssh"
      ? await api.sshAliases()
      : (await api.hostInfo("local")).docker?.containers.map(container => container.name) ?? [];
    const configured = new Set(useHosts.getState().hosts.map(host => host.id));
    setPicker({ kind, targets: candidates.filter(name => !configured.has(`${kind}:${name}`)) });
    setTarget("");
  });

  return <><SettingsGroup action={visible("hosts.detect") &&
    <button type="button" className="btn btn-outline btn-sm" data-row="hosts.detect"
      data-settings-section="hosts.detect" data-settings-search-title={t("settings.a.detect")} disabled={busy}
      onClick={() => run(async () => useHosts.setState({ hosts: await api.hostsDetect() }))}>
      <Icon name="refresh" />{t("settings.a.detect")}
    </button>}>
    {visible("hosts.auto-reconnect") && <SettingsRow id="hosts.auto-reconnect"
      label={t("vm21.autoReconnect")} description={t("vm21.autoReconnectDescription")}>
      <Switch id="hosts.auto-reconnect" aria-label={t("vm21.autoReconnect")}
        checked={hostsOps.auto_reconnect} disabled={busy}
        onCheckedChange={auto_reconnect => run(() => setHostsOps({ ...hostsOps, auto_reconnect }), writeError)} />
    </SettingsRow>}
    {visible("hosts.list") && <div data-row="hosts.list" data-settings-section="hosts.list"
      data-settings-search-title={t("settings.hosts.list")} aria-busy={busy}>
      {hosts.map(host => <HostSettings key={host.id} host={host} busy={busy} run={run} />)}
      <SettingsRow label={t("vm21.addHost")} description={t("vm21.addDescription")} hint={t("vm21.experimental")}>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => pick("ssh")}>{t("vm21.addSsh")}</button>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => pick("docker")}>{t("vm21.addDocker")}</button>
      </SettingsRow>
      {picker && <form onSubmit={e => {
        e.preventDefault();
        if (!target) return;
        run(async () => {
          const added = picker.kind === "ssh" ? await api.hostsAddSsh(target) : await api.hostsAddDocker(target);
          useHosts.setState(state => ({ hosts: [...state.hosts.filter(h => h.id !== added.id), added] }));
          setPicker(undefined);
        });
      }}>
        <SettingsRow label={t(picker.kind === "ssh" ? "vm21.sshAlias" : "vm21.runningContainer")}
          description={t(picker.targets.length ? "vm21.selectHost" : picker.kind === "ssh" ? "vm21.noSsh" : "vm21.noDocker")}>
          {picker.targets.length > 0 && <select aria-label={t(picker.kind === "ssh" ? "vm21.sshAlias" : "vm21.runningContainer")}
            value={target} disabled={busy}
            onChange={e => setTarget(e.currentTarget.value)}>
            <option value="">{t("vm21.selectOption")}</option>
            {picker.targets.map(name => <option key={name} value={name}>{name}</option>)}
          </select>}
          <button type="submit" className="btn btn-primary btn-sm" disabled={busy || !target}>{t("vm21.addHost")}</button>
        </SettingsRow>
      </form>}
    </div>}
    {error && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}
  </SettingsGroup>
    <SettingsGroup>
      {([["hosts.ssh-keys", "ssh", "ub25.title", "ub25.description"], ["hosts.wsl", "wsl", "op15.title", "op15.description"], ["hosts.backups", "backups", "op16.title", "op16.description"]] as const).map(([id, tab, title, description]) => visible(id) &&
        <SettingsRow key={id} id={id} label={t(title)} description={t(description)} hint={tab === "wsl" && localInfo && !hasWsl ? t("settings.look17.wslNotDetected") : undefined}>
          <button id={id} type="button" className="btn btn-ghost btn-sm" aria-label={t(`settings.look17.manage.${tab}`)} disabled={!local || tab === "wsl" && !hasWsl} onClick={() => setPanel(tab)}>{t(`settings.look17.manage.${tab}`)}<span aria-hidden="true"> ›</span></button>
        </SettingsRow>)}
    </SettingsGroup>
    {visible("hosts.watchdog") && <WatchdogRules />}
    {panel && local && <HostPanel hostId={local.id} name={local.name} initialTab={panel} onClose={() => setPanel(null)} />}
  </>;
}

export const pane = {
  id: "hosts", group: "machines", icon: "server", order: 0,
  titleKey: "settings.section.hosts", descKey: "settings.pane.hosts.description",
  entries: [
    { id: "hosts.auto-reconnect", titleKey: "vm21.autoReconnect", descKey: "vm21.autoReconnectDescription", keywords: ["reconnect", "retry", "kết nối lại"] },
    { id: "hosts.ssh-keys", titleKey: "ub25.title", descKey: "ub25.description", keywords: ["SSH", "key", "khoá", "ed25519", "authorized_keys", "ssh-keygen"] },
    { id: "hosts.watchdog", titleKey: "ub23.title", descKey: "ub23.rulesDescription", keywords: ["watchdog", "RAM", "CPU", "giám sát", "tiến trình", "process"] },
    { id: "hosts.backups", titleKey: "op16.title", descKey: "op16.description", keywords: ["backup", "restore", "sao lưu", "khôi phục"] },
    { id: "hosts.wsl", titleKey: "op15.title", descKey: "op15.description", keywords: ["WSL", "distro", "Ubuntu", "export", "import", "clone", "xuất", "nhập", "dừng", "nhân bản"] },
    { id: "hosts.list", titleKey: "settings.hosts.list", descKey: "vm21.workFolderDescription", keywords: ["WSL", "local", "SSH", "Docker"] },
    { id: "hosts.detect", titleKey: "settings.a.detect", keywords: ["detect", "phát hiện"] },
  ],
  Component: HostsSection,
} satisfies SettingsPane;
