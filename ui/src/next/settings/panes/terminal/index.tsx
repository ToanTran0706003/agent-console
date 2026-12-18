import { FontPicker } from "../../../../features/fonts/FontPicker";
import { ErrorMessage } from "../../../../ui/ErrorState";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import type { AvailableShells } from "../../../../bindings/AvailableShells";
import type { ShellChoice } from "../../../../bindings/ShellChoice";
import type { PtyInfo } from "../../../../bindings/PtyInfo";
import { formatDateTime, useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSessions } from "../../../../state/sessions";
import { tabById } from "../../../../state/tabs";
import { Icon } from "../../../../ui/Icon";
import { Modal } from "../../../../ui/Modal";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import { terminalColour } from "../../../../features/terminal/theme";
import type { SettingsPane } from "../../../settingsSections";
import { ColorField, Disclosure, NumberField, Segmented, SettingsGroup, SettingsRow } from "../../primitives";
import { NumberInput, TextRow, useBlockEditor } from "./fields";
import { colourSlots, flags, hostSetting, numbers, terminalEntries } from "./rows";
import "./terminal-settings.css";

function RunningTerminals({ children }: { children: ReactNode }) {
  const api = useApi(), t = useT();
  const [list, setList] = useState<PtyInfo[]>([]);
  const [error, setError] = useState<string | DescribedError>("");
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [localSelection, setLocalSelection] = useState<PtyInfo[] | null>(null);
  const [stopped, setStopped] = useState<number | null>(null);
  const sessions = useSessions(s => s.byId);
  const mounted = useRef(false);
  const refreshButton = useRef<HTMLButtonElement>(null);
  const sessionFor = (info: PtyInfo) => {
    const tab = info.id.startsWith("tab:") ? tabById(info.id.slice("tab:".length)) : undefined;
    return sessions[tab?.session_id ?? info.id] ?? sessions[info.id.replace(/:shell$/, "")];
  };
  const titleFor = (info: PtyInfo) => {
    const tab = info.id.startsWith("tab:") ? tabById(info.id.slice("tab:".length)) : undefined;
    return [info.title, tab && t("tab.terminal", { n: tab.target ?? "" }), sessionFor(info)?.title].filter((value, index, values) => value && values.indexOf(value) === index).join(" · ") || info.id;
  };
  const local = list.filter(info => {
    const owner = sessionFor(info);
    return !info.id.startsWith("host-quick:") && (!owner || owner.host_id === "local") && !/(?:^|[\\/])(?:ssh|wsl|tmux)(?:\.exe)?$/i.test(info.title ?? "");
  });
  const stopLocal = async () => {
    if (!localSelection) return;
    setBusy(true);
    setError("");
    try {
      const matches = (info: PtyInfo, current: PtyInfo) => current.id === info.id && current.pid === info.pid && current.started_at === info.started_at;
      const before = await api.ptyList();
      const targets = localSelection.filter(info => before.some(current => matches(info, current)));
      const count = await api.hostStopAllLocal(targets.map(info => info.id));
      const next = await api.ptyList();
      if (mounted.current) {
        setStopped(count);
        setList(next);
        const remaining = targets.filter(info => next.some(current => matches(info, current)));
        setLocalSelection(remaining.length ? remaining : null);
        if (remaining.length) setError(t("m34.stopPartial"));
      }
    } catch (e) { if (mounted.current) setError(describeError(e)); }
    finally { if (mounted.current) setBusy(false); }
  };
  const refresh = async (kill?: string, all = false) => {
    setBusy(true);
    setError("");
    setStopped(null);
    try {
      // S-SE-3: use the actual stopped count, not the possibly stale displayed list.
      if (all) {
        const count = await api.ptyKillAll();
        if (mounted.current) { setStopped(count); setConfirm(false); }
      }
      if (kill !== undefined) await api.ptyKill(kill);
      const next = await api.ptyList();
      if (mounted.current) { setList(next); setError(""); }
    } catch (e) { if (mounted.current) setError(describeError(e)); }
    finally { if (mounted.current) setBusy(false); }
  };
  useEffect(() => { mounted.current = true; void refresh(); return () => { mounted.current = false; }; }, [api]);
  useEffect(() => {
    if (!busy && !confirm && !localSelection && stopped !== null) refreshButton.current?.focus();
  }, [busy, confirm, localSelection, stopped]);
  return <SettingsGroup title={t("settings.t.running")} description={t("settings.t.runningDescription")} action={<div className="terminal-process-actions">
    <button ref={refreshButton} className="btn btn-outline btn-sm" type="button" disabled={busy} aria-busy={busy} onClick={() => void refresh()}><Icon name="refresh" />{t("settings.t.refresh")}</button>
    <button className="btn btn-destructive btn-sm" type="button" disabled={busy || !list.length} onClick={() => { setError(""); setConfirm(true); }}><Icon name="stop" />{t("settings.t.killAll")}</button>
    <Tooltip content={t("m34.stopLocal")}><button className="btn btn-destructive btn-sm" type="button" aria-label={t("m34.stopLocal")} disabled={busy || !local.length} onClick={() => { setError(""); setLocalSelection(local); }}><Icon name="stop" /></button></Tooltip>
  </div>}>
    {children}
    <div data-row="terminal.running" data-settings-section="terminal.running" data-settings-search-title={t("settings.t.running")} className="terminal-processes">
      {error && !confirm && !localSelection && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}
      {stopped !== null && <p role="status" className="settings-description">{t("settings.t.stopped", { n: stopped })}</p>}
      {list.length > 0 && <table aria-label={t("settings.t.running")}><thead><tr><th>{t("settings.t.title")}</th><th>{t("settings.t.pid")}</th><th>{t("settings.t.started")}</th><th>{t("settings.t.actions")}</th></tr></thead>
        <tbody>{list.map(info => {
          // M27-T02: a terminal tab's shell (`tab:<tab id>`) is named "Terminal n" and its session
          const title = titleFor(info);
          return <tr key={info.id}>
          <td><Tooltip content={title}><span className="terminal-process-title" aria-label={title}>{title}</span></Tooltip></td>
          <td>{info.pid ?? t("settings.t.unavailable")}</td><td><time dateTime={info.started_at}>{formatDateTime(info.started_at)}</time></td>
          <td><button className="btn btn-destructive btn-xs" type="button" disabled={busy} aria-label={t("settings.t.killNamed", { name: info.title ?? info.id })} onClick={() => void refresh(info.id)}><Icon name="stop" size={12} />{t("settings.t.kill")}</button></td>
        </tr>; })}</tbody></table>}
      {!busy && !list.length && <p role="status" className="settings-description settings-empty">{t("settings.t.empty")}</p>}
    </div>
    {confirm && <Modal size="confirm" role="alertdialog" title={t("settings.t.killAll")} description={t("settings.t.killAllDescription", { n: list.length })} closeDisabled={busy} onClose={() => setConfirm(false)} footer={<>
      <button type="button" className="btn btn-outline" autoFocus disabled={busy} onClick={() => setConfirm(false)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void refresh(undefined, true)}><Icon name="stop" />{t("settings.t.killAll")}</button>
    </>}>{error && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}</Modal>}
    {localSelection && <Modal size="confirm" role="alertdialog" title={t("m34.stopLocal")} description={t("m34.stopLocalDescription")} closeDisabled={busy} onClose={() => setLocalSelection(null)} footer={<>
      <button type="button" className="btn btn-outline" autoFocus disabled={busy} onClick={() => setLocalSelection(null)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void stopLocal()}><Icon name="stop" />{t("m34.stopLocal")}</button>
    </>}><ul>{localSelection.map(info => <li key={info.id}>{titleFor(info)}</li>)}</ul>{error && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}</Modal>}
  </SettingsGroup>;
}

export function TerminalPane() {
  const t = useT();
  const api = useApi();
  const hintPrefix = useId();
  const [available, setAvailable] = useState<AvailableShells | null>(null);
  const probe = useRef<{ api: typeof api; promise: Promise<AvailableShells> } | null>(null);
  useEffect(() => {
    let live = true;
    setAvailable(null);
    // Reuse the mount's request when React replays effects in Strict Mode.
    if (probe.current?.api !== api) probe.current = { api, promise: api.terminalAvailableShells() };
    void probe.current.promise.then(result => { if (live) setAvailable(result); }, () => {});
    return () => { live = false; };
  }, [api]);
  const { value: s, save, errors, revision } = useBlockEditor("terminal");
  const [customShell, setCustomShell] = useState(false);
  const [linkError, setLinkError] = useState<string | DescribedError>("");
  const [customScrollback, setCustomScrollback] = useState(false);
  const [contrastDraft, setContrastDraft] = useState(s.min_contrast ?? 4.5);
  useEffect(() => setContrastDraft(s.min_contrast ?? 4.5), [s.min_contrast, revision]);
  const contrastMode = s.min_contrast === null ? "auto" : s.min_contrast === 1 ? "off" : "custom";
  const row = (key: string) => `terminal.${key}`;
  const label = (key: string) => t(`settings.t.${key}`);
  const description = (key: string) => label(`${key}Description`);
  const showCustomScrollback = customScrollback || ![5000, 10000, 25000, 50000].includes(s.scrollback);
  const change = (key: keyof typeof s, value: typeof s[keyof typeof s]) => save(row(key), { [key]: value });
  const switches = (group: string) => flags.filter(f => f.group === group).map(({ key }) => <SettingsRow key={key} id={row(key)} label={label(key)} description={description(key)} error={errors[row(key)]}>
    <Switch id={row(key)} aria-label={label(key)} checked={s[key]} onCheckedChange={v => void change(key, v)} />
  </SettingsRow>);
  const numeric = (group: string) => numbers.filter(n => n.group === group).map(({ key, min, max, integer }) => {
    const onClear = ["padding_x", "padding_y"].includes(key) ? () => void change(key, null) : undefined;
    return integer ? <NumberField key={`${key}-${revision}`} id={row(key)} label={label(key)} description={description(key)}
      value={s[key]} integer min={min} max={max} error={errors[row(key)]} suffix={["font_size", "padding_x", "padding_y"].includes(key) ? "px" : undefined}
      onChange={v => void change(key, v)} onClear={onClear} /> :
      <SettingsRow key={`${key}-${revision}`} id={row(key)} label={label(key)} description={description(key)} error={errors[row(key)]}>
        <NumberInput id={row(key)} label={label(key)} value={s[key]} min={min} max={max} step={0.1} onChange={v => void change(key, v)} onClear={onClear} />
      </SettingsRow>;
  });
  const text = (key: "font_family" | "word_separator") => <TextRow id={row(key)} label={label(key)} description={description(key)} value={s[key] ?? ""} error={errors[row(key)]}
    onCommit={v => change(key, key === "word_separator" ? v || null : v)} />;
  const shellKinds: ShellChoice["kind"][] = ["auto", "windows_power_shell", "power_shell7", "cmd", "git_bash", "custom"];
  const shellProbeKeys = { windows_power_shell: "windows_powershell", power_shell7: "powershell7", cmd: "cmd", git_bash: "git_bash" } as const;
  const missing = (kind: ShellChoice["kind"]) => kind in shellProbeKeys && available?.[shellProbeKeys[kind as keyof typeof shellProbeKeys]] === false;
  const shellHintId = (kind: string) => `${hintPrefix}-${kind}`;
  const shellHints = shellKinds.filter(missing).map(kind => <span key={kind} id={shellHintId(kind)}
    className={`terminal-shell-hint${s.shell.kind === kind ? " terminal-shell-warning" : ""}`} role={s.shell.kind === kind ? "status" : undefined}>
    {s.shell.kind === kind && <Icon name="alert" size={12} />}{t("settings.t.missingShell", { name: label(`shell.${kind}`) })}
  </span>);
  const powerShellKinds = ["auto", "windows_power_shell", "power_shell7"] as const;
  const isPowerShell = powerShellKinds.some(kind => kind === s.shell.kind);
  const themeRow = (key: "theme_dark" | "theme_light") => <SettingsRow id={row(key)} label={label(key)} error={errors[row(key)]} description={description(key)}>
    <select id={row(key)} className="select" value={s[key]} disabled={key === "theme_light" && !s.use_separate_light} onChange={e => void change(key, e.target.value)}>
      <option value="">{t("settings.t.appTokens")}</option><option value="app">{t("settings.t.appSurface")}</option><option value="terminal">{t("settings.t.terminalPalette")}</option>
      {s[key] && !["app", "terminal"].includes(s[key]) && <option value={s[key]}>{s[key]}</option>}
    </select>
  </SettingsRow>;
  return <div className="terminal-settings">
    <SettingsGroup title={label("typography")}><SettingsRow id={row("font_family")} label={label("font_family")} description={description("font_family")} error={errors[row("font_family")]}>
      <FontPicker id={row("font_family")} label={label("font_family")} kind="terminal" value={s.font_family} size={s.font_size} lineHeight={s.line_height} onCommit={font_family => change("font_family", font_family)} />
    </SettingsRow>{numeric("typography")}
      {(["font_weight", "font_weight_bold"] as const).map(key => <SettingsRow key={key} id={row(key)} label={label(key)} description={description(key)} error={errors[row(key)]}>
        <select id={row(key)} className="select" value={s[key]} onChange={e => void change(key, Number(e.target.value))}>
          {Array.from({ length: 9 }, (_, i) => (i + 1) * 100).map(weight => <option key={weight} value={weight}>{weight}</option>)}
        </select>
      </SettingsRow>)}
    </SettingsGroup>
    <SettingsGroup title={label("cursor")}>
      <SettingsRow id={row("cursor_style")} label={label("cursor_style")} description={description("cursor_style")} error={errors[row("cursor_style")]}>
        <Segmented label={label("cursor_style")} value={s.cursor_style} options={(["block", "bar", "underline"] as const).map(value => ({ value, label: label(value) }))} onChange={v => void change("cursor_style", v)} />
      </SettingsRow>{switches("cursor")}
    </SettingsGroup>
    <SettingsGroup title={label("scrolling")}>
      <SettingsRow id={row("scrollback_preset")} label={label("scrollback_preset")} description={description("scrollback_preset")} error={errors[row("scrollback")]}>
        <div className="terminal-scrollback">
        <span className="select-wrap"><select id={row("scrollback_preset")} className="select" value={showCustomScrollback ? "custom" : String(s.scrollback)} onChange={e => { setCustomScrollback(e.target.value === "custom"); if (e.target.value !== "custom") void change("scrollback", Number(e.target.value)); }}>
          {[5000, 10000, 25000, 50000].map(n => <option key={n} value={n}>{t("settings.t.lines", { count: n.toString().replace(/\B(?=(\d{3})+(?!\d))/g, " ") })}</option>)}<option value="custom">{label("custom")}</option>
        </select></span>
        {showCustomScrollback && <><NumberInput key={revision} id={row("scrollback")} label={label("scrollback")} value={s.scrollback} min={0} max={100000} step={1} onChange={v => void change("scrollback", v)} /><span className="settings-description">{label("linesUnit")}</span></>}
        </div>
      </SettingsRow>{numeric("scrolling")}{switches("scrolling")}
    </SettingsGroup>
    <SettingsGroup title={label("clipboard")}>{switches("clipboard")}{text("word_separator")}</SettingsGroup>
    <SettingsGroup title={label("colours")}>
      <SettingsRow id={row("min_contrast")} label={label("min_contrast")} description={description("min_contrast")} error={errors[row("min_contrast")]}>
        <div className="terminal-contrast">
          <Segmented label={label("min_contrast")} value={contrastMode} options={(["auto", "off", "custom"] as const).map(value => ({ value, label: label(`contrast.${value}`) }))}
            onChange={v => void change("min_contrast", v === "auto" ? null : v === "off" ? 1 : 4.5)} />
          {contrastMode === "custom" && <>
            <div className="terminal-scrollback"><NumberInput key={revision} id={row("contrast_target")} label={label("contrast.target")} value={s.min_contrast} min={1} max={21} step={0.1} onChange={v => void change("min_contrast", v)} /><span className="settings-description">:1</span></div>
            <input type="range" aria-label={label("contrast.target")} aria-valuetext={`${contrastDraft}:1`} min={1.1} max={21} step={0.1} value={contrastDraft}
              onChange={e => setContrastDraft(Number(e.target.value))}
              onPointerUp={() => { if (contrastDraft !== s.min_contrast) void change("min_contrast", contrastDraft); }}
              onKeyUp={e => { if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(e.key) && contrastDraft !== s.min_contrast) void change("min_contrast", contrastDraft); }} />
            <div className="terminal-contrast-captions settings-description"><span>{label("contrast.subtle")}</span><span>{label("contrast.strong")}</span></div>
          </>}
        </div>
      </SettingsRow>
      {switches("colours")}{themeRow("theme_dark")}{themeRow("theme_light")}
      <Disclosure title={label("color_overrides")} sectionId={row("color_overrides")} forceOpen={!!errors[row("color_overrides")]}>
        <div data-row={row("color_overrides")}>
          <div className="terminal-colour-heading">
            <p className="settings-description">{description("color_overrides")}</p>
            {Object.keys(s.color_overrides).length > 0 && <button className="btn btn-outline btn-sm" type="button" onClick={() => void change("color_overrides", {})}>{label("resetColours")}</button>}
          </div>
          {errors[row("color_overrides")] && <div role="alert" className="settings-error"><Icon name="alert" size={12} /><ErrorMessage error={errors[row("color_overrides")]!} /></div>}
          <div className="terminal-colour-grid">
            {colourSlots.map(slot => <ColorField key={`${slot}-${revision}`} id={`terminal.color.${slot}`} label={t(`settings.t.color.${slot}`)} value={s.color_overrides[slot] ?? ""} fallback={terminalColour(s, slot)}
              onChange={v => void save(row("color_overrides"), latest => ({ color_overrides: { ...latest.color_overrides, [slot]: v } }))} />)}
          </div>
        </div>
      </Disclosure>
    </SettingsGroup>
    <SettingsGroup title={label("layout")}>{numeric("layout")}</SettingsGroup>
    <SettingsGroup title={label("rendering")}>
      <SettingsRow id={row("gpu")} label={label("gpu")} description={description("gpu")} error={errors[row("gpu")]}>
        <Segmented label={label("gpu")} value={s.gpu} options={(["auto", "on", "off"] as const).map(value => ({ value, label: label(`gpu.${value}`) }))} onChange={v => void change("gpu", v)} />
      </SettingsRow>
    </SettingsGroup>
    <SettingsGroup title={label("attention")}>{switches("attention")}</SettingsGroup>
    <SettingsGroup title={label("shellGroup")}>
      <SettingsRow id={row("shell")} label={label("shell")} description={description("shell")} error={errors[row("shell")]} hint={shellHints.length ? shellHints : undefined}>
        <select id={row("shell")} className="select" value={customShell || s.shell.kind === "custom" ? "custom" : isPowerShell ? "auto" : s.shell.kind} onChange={e => {
          const kind = e.target.value as ShellChoice["kind"];
          setCustomShell(kind === "custom");
          if (kind !== "custom" && !(kind === "auto" && isPowerShell)) void change("shell", { kind });
        }}>{(["auto", "cmd", "git_bash", "custom"] as const).map(kind => <option key={kind} value={kind} disabled={missing(kind)} aria-disabled={missing(kind) || undefined} aria-describedby={missing(kind) ? shellHintId(kind) : undefined}>{label(kind === "auto" ? "powerShell" : `shell.${kind}`)}</option>)}</select>
      </SettingsRow>
      {!customShell && isPowerShell && <SettingsRow id={row("powershell_version")} label={label("powerShellVersion")}
        description={label(available?.powershell7 === false ? "powerShellFallback" : "powerShellVersionDescription")}
        hint={available?.powershell7 === false ? <a className="btn btn-link btn-sm" href="https://github.com/PowerShell/PowerShell/releases/latest" onClick={e => {
          e.preventDefault(); void api.openUrl(e.currentTarget.href).catch(e => setLinkError(describeError(e)));
        }}>{label("downloadPowerShell")}</a> : undefined}>
        <div className="terminal-powershell" aria-describedby={shellKinds.filter(missing).map(shellHintId).join(" ") || undefined}>
          <Segmented label={label("powerShellVersion")} value={s.shell.kind} options={powerShellKinds.map(value => ({ value,
            label: value === "power_shell7" ? label("powerShell7") : label(`shell.${value}`), disabled: missing(value) }))}
            onChange={kind => void change("shell", { kind })} />
        </div>
      </SettingsRow>}
      {linkError && <div role="alert" className="settings-error"><ErrorMessage error={linkError} /></div>}
      {(customShell || s.shell.kind === "custom") && <TextRow id={row("shell_path")} label={label("shell_path")} description={description("shell_path")} value={s.shell.kind === "custom" ? s.shell.path : ""} error={errors[row("shell")]}
        onCommit={path => change("shell", { kind: "custom", path })} />}
    </SettingsGroup>
    <RunningTerminals>
      <SettingsRow id={hostSetting.id} label={t(hostSetting.titleKey)} description={t(hostSetting.descKey)} error={errors[hostSetting.id]}>
        <Switch id={hostSetting.id} aria-label={t(hostSetting.titleKey)} checked={s.keep_terminals_running} onCheckedChange={v => void change("keep_terminals_running", v)} />
      </SettingsRow>
    </RunningTerminals>
    <SettingsGroup title={label("limits")}>{numeric("limits")}</SettingsGroup>
  </div>;
}

export const pane = { id: "terminal", group: "agents", icon: "terminal", order: 3, titleKey: "settings.t.pane", descKey: "settings.t.description", entries: terminalEntries, Component: TerminalPane } satisfies SettingsPane;
