import { useEffect, useRef, useState } from "react";
import type { ShellChoice } from "../../../../bindings/ShellChoice";
import type { PtyInfo } from "../../../../bindings/PtyInfo";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import { terminalColour } from "../../../terminal/theme";
import type { SettingsPane } from "../../registry";
import { ColorField, Disclosure, NumberField, Segmented, SettingsGroup, SettingsRow } from "../../primitives";
import { TextRow, useBlockEditor } from "./fields";
import { colourSlots, flags, numbers, terminalEntries } from "./rows";
import "./terminal-settings.css";

function RunningTerminals() {
  const api = useApi(), t = useT();
  const [list, setList] = useState<PtyInfo[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const mounted = useRef(false);
  const refresh = async (kill?: string) => {
    setBusy(true);
    try {
      if (kill !== undefined) await api.ptyKill(kill);
      const next = await api.ptyList();
      if (mounted.current) { setList(next); setError(""); }
    } catch (e) { if (mounted.current) setError(errorText(e)); }
    finally { if (mounted.current) setBusy(false); }
  };
  useEffect(() => { mounted.current = true; void refresh(); return () => { mounted.current = false; }; }, [api]);
  return <SettingsGroup title={t("settings.t.running")} action={<button className="btn btn-outline btn-sm" type="button" disabled={busy} aria-busy={busy} onClick={() => void refresh()}><Icon name="refresh" />{t("settings.t.refresh")}</button>}>
    <div data-row="terminal.running" data-settings-section="terminal.running" data-settings-search-title={t("settings.t.running")} className="terminal-processes">
      {error && <p role="alert" className="settings-error">{error}</p>}
      <table aria-label={t("settings.t.running")}><thead><tr><th>{t("settings.t.title")}</th><th>{t("settings.t.pid")}</th><th>{t("settings.t.started")}</th><th>{t("settings.t.actions")}</th></tr></thead>
        <tbody>{list.map(info => <tr key={info.id}>
          <td><Tooltip content={info.title ?? info.id}><span className="terminal-process-title" aria-label={info.title ?? info.id}>{info.title ?? info.id}</span></Tooltip></td>
          <td>{info.pid ?? t("settings.t.unavailable")}</td><td><time dateTime={info.started_at}>{new Date(info.started_at).toLocaleString()}</time></td>
          <td><button className="btn btn-destructive btn-xs" type="button" disabled={busy} aria-label={t("settings.t.killNamed", { name: info.title ?? info.id })} onClick={() => void refresh(info.id)}><Icon name="stop" size={12} />{t("settings.t.kill")}</button></td>
        </tr>)}</tbody></table>
      {!busy && !list.length && <p role="status" className="settings-description">{t("settings.t.empty")}</p>}
    </div>
  </SettingsGroup>;
}

export function TerminalPane() {
  const t = useT();
  const { value: s, save, errors, revision } = useBlockEditor("terminal");
  const [customShell, setCustomShell] = useState(false);
  const [customScrollback, setCustomScrollback] = useState(false);
  const row = (key: string) => `terminal.${key}`;
  const label = (key: string) => t(`settings.t.${key}`);
  const change = (key: keyof typeof s, value: typeof s[keyof typeof s]) => save(row(key), { [key]: value });
  const switches = (group: string) => flags.filter(f => f.group === group).map(({ key }) => <SettingsRow key={key} id={row(key)} label={label(key)} error={errors[row(key)]}>
    <Switch id={row(key)} aria-label={label(key)} checked={s[key]} onCheckedChange={v => void change(key, v)} />
  </SettingsRow>);
  const numeric = (group: string) => numbers.filter(n => n.group === group).map(({ key, min, max, integer }) => <NumberField key={`${key}-${revision}`} id={row(key)} label={label(key)}
    description={key === "max_terminals" ? t("settings.t.nextSpawn") : ["min_contrast", "padding_x", "padding_y"].includes(key) ? t("settings.t.automaticHint") : undefined}
    value={s[key]} integer={integer} min={min} max={max} error={errors[row(key)]}
    onChange={v => void change(key, v)} onClear={s[key] === null || ["min_contrast", "padding_x", "padding_y"].includes(key) ? () => void change(key, null) : undefined} />);
  const text = (key: "font_family" | "word_separator" | "theme_dark" | "theme_light") => <TextRow id={row(key)} label={label(key)} value={s[key] ?? ""} error={errors[row(key)]}
    onCommit={v => change(key, key === "word_separator" ? v || null : v)} />;
  const shellKinds: ShellChoice["kind"][] = ["auto", "windows_power_shell", "power_shell7", "cmd", "git_bash", "custom"];
  const themeRow = (key: "theme_dark" | "theme_light") => <SettingsRow id={row(key)} label={label(key)} error={errors[row(key)]} description={t("settings.t.themeHint")}>
    <select id={row(key)} className="select" value={s[key]} disabled={key === "theme_light" && !s.use_separate_light} onChange={e => void change(key, e.target.value)}>
      <option value="">{t("settings.t.appTokens")}</option><option value="app">{t("settings.t.appSurface")}</option><option value="terminal">{t("settings.t.terminalPalette")}</option>
      {s[key] && !["app", "terminal"].includes(s[key]) && <option value={s[key]}>{s[key]}</option>}
    </select>
  </SettingsRow>;
  return <div className="terminal-settings">
    <SettingsGroup title={label("typography")}>{text("font_family")}{numeric("typography")}</SettingsGroup>
    <SettingsGroup title={label("cursor")}>
      <SettingsRow id={row("cursor_style")} label={label("cursor_style")} error={errors[row("cursor_style")]}>
        <Segmented label={label("cursor_style")} value={s.cursor_style} options={(["block", "bar", "underline"] as const).map(value => ({ value, label: label(value) }))} onChange={v => void change("cursor_style", v)} />
      </SettingsRow>{switches("cursor")}
    </SettingsGroup>
    <SettingsGroup title={label("scrolling")}>
      <SettingsRow id={row("scrollback_preset")} label={label("scrollback_preset")} error={errors[row("scrollback")]}>
        <select id={row("scrollback_preset")} className="select" value={!customScrollback && [5000, 10000, 25000, 50000].includes(s.scrollback) ? String(s.scrollback) : "custom"} onChange={e => { setCustomScrollback(e.target.value === "custom"); if (e.target.value !== "custom") void change("scrollback", Number(e.target.value)); }}>
          {[5000, 10000, 25000, 50000].map(n => <option key={n} value={n}>{t("settings.t.lines", { count: n })}</option>)}<option value="custom">{label("custom")}</option>
        </select>
      </SettingsRow>{numeric("scrolling")}{switches("scrolling")}
    </SettingsGroup>
    <SettingsGroup title={label("clipboard")}>{switches("clipboard")}{text("word_separator")}</SettingsGroup>
    <SettingsGroup title={label("colours")}>{numeric("colours")}{switches("colours")}{themeRow("theme_dark")}{themeRow("theme_light")}
      <SettingsRow id={row("color_overrides")} label={label("color_overrides")} error={errors[row("color_overrides")]}>
        <button className="btn btn-outline btn-sm" type="button" onClick={() => void change("color_overrides", {})}>{label("resetColours")}</button>
      </SettingsRow>
      <Disclosure title={label("color_overrides")} forceOpen={!!errors[row("color_overrides")]}>
        {colourSlots.map(slot => <ColorField key={`${slot}-${revision}`} id={`terminal.color.${slot}`} label={t(`settings.t.color.${slot}`)} value={s.color_overrides[slot] ?? ""} fallback={terminalColour(s, slot)}
          onChange={v => void save(row("color_overrides"), latest => ({ color_overrides: { ...latest.color_overrides, [slot]: v } }))} />)}
      </Disclosure>
    </SettingsGroup>
    <SettingsGroup title={label("layout")}>{numeric("layout")}</SettingsGroup>
    <SettingsGroup title={label("attention")}>{switches("attention")}</SettingsGroup>
    <SettingsGroup title={label("shellGroup")}>
      <SettingsRow id={row("shell")} label={label("shell")} description={t("settings.t.nextSpawn")} error={errors[row("shell")]}>
        <select id={row("shell")} className="select" value={customShell || s.shell.kind === "custom" ? "custom" : s.shell.kind} onChange={e => {
          const kind = e.target.value as ShellChoice["kind"];
          setCustomShell(kind === "custom");
          if (kind !== "custom") void change("shell", { kind });
        }}>{shellKinds.map(kind => <option key={kind} value={kind}>{label(`shell.${kind}`)}</option>)}</select>
      </SettingsRow>
      <TextRow id={row("shell_path")} label={label("shell_path")} disabled={!customShell && s.shell.kind !== "custom"} description={t("settings.t.nextSpawn")} value={s.shell.kind === "custom" ? s.shell.path : ""} error={errors[row("shell")]}
        onCommit={path => change("shell", { kind: "custom", path })} />
    </SettingsGroup>
    <RunningTerminals />
    <SettingsGroup title={label("limits")}>{numeric("limits")}</SettingsGroup>
  </div>;
}

export const pane = { id: "terminal", group: "workflows", icon: "terminal", order: 7, titleKey: "settings.t.pane", descKey: "settings.t.description", entries: terminalEntries, Component: TerminalPane } satisfies SettingsPane;
