import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi as vitest } from "vitest";
import type { AvailableShells } from "../../../../bindings/AvailableShells";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import { terminalEntries } from "./rows";
import en from "../../../../i18n/settings/t.en";
import vi from "../../../../i18n/settings/t.vi";
import css from "./terminal-settings.css?raw";

test("S-GL custom scrollback reserves seven digits, padding, borders and native spinner", () => {
  expect(css.split("\n")[0]).toBe("/* @scale-checked */");
  const rule = css.match(/\.terminal-scrollback > \.settings-number\s*\{([^}]+)\}/)?.[1];
  expect(rule?.match(/width:\s*([^;]+);/)?.[1]).toBe("calc(8ch + var(--space-6) + 2px + var(--space-5))");
  expect(settingsCss).toMatch(/\.settings-number\s*\{[^}]*width: 96px;[^}]*font-variant-numeric: tabular-nums;/);
});
import settingsCss from "../../../../ui/settings.css?raw";
import { useUi } from "../../../../state/ui";
import { useSessions } from "../../../../state/sessions";
import { colourSlots } from "./rows";

beforeEach(() => setLanguage("en"));

test("terminal hosting is opt-in and the setting applies to new local terminals", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const control = await screen.findByRole("switch", { name: "Keep terminals running after Termplex closes" });
  expect(control).not.toBeChecked();
  expect(screen.getByText("New local terminals can survive quit. Turning this off ends hosted terminals on quit.")).toBeVisible();
  expect(api.calls.filter(c => c.name === "settingsSet")).toEqual([]);
  await user.click(control);
  await waitFor(() => expect(api.seed.settings.terminal.keep_terminals_running).toBe(true));
  await user.click(control);
  await waitFor(() => expect(api.seed.settings.terminal.keep_terminals_running).toBe(false));
});

// S-SE-3 (terminal.5/5a/5b)
test("contrast modes save the whole block and show target and slider only for Custom", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const group = await screen.findByRole("radiogroup", { name: "Minimum contrast" });
  expect(within(group).getByRole("radio", { name: "Automatic" })).toBeChecked();
  expect(screen.queryByRole("spinbutton", { name: "Contrast target" })).toBeNull();
  expect(screen.queryByRole("slider", { name: "Contrast target" })).toBeNull();
  const original = structuredClone(api.seed.settings.terminal);
  await user.click(within(group).getByRole("radio", { name: "Custom" }));
  await waitFor(() => expect(api.seed.settings.terminal.min_contrast).toBe(4.5));
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)?.args).toEqual([{ terminal: { ...original, min_contrast: 4.5 } }]);
  const target = screen.getByRole("spinbutton", { name: "Contrast target" });
  expect(target).toHaveAttribute("step", "0.1");
  await user.clear(target);
  await user.type(target, "30{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.min_contrast).toBe(21));
  const slider = screen.getByRole("slider", { name: "Contrast target" });
  fireEvent.change(slider, { target: { value: "6" } });
  expect(api.seed.settings.terminal.min_contrast).toBe(21);
  fireEvent.pointerUp(slider);
  await waitFor(() => expect(api.seed.settings.terminal.min_contrast).toBe(6));
  await user.click(within(group).getByRole("radio", { name: "Off" }));
  await waitFor(() => expect(api.seed.settings.terminal.min_contrast).toBe(1));
  expect(screen.queryByRole("slider")).toBeNull();
  await user.click(within(group).getByRole("radio", { name: "Automatic" }));
  await waitFor(() => expect(api.seed.settings.terminal.min_contrast).toBeNull());
});

// S-SE-3 (terminal.5)
test.each([1, 8])("stored contrast %s restores its mode", async value => {
  const api = new FakeApi();
  api.seed.settings.terminal.min_contrast = value;
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const group = await screen.findByRole("radiogroup", { name: "Minimum contrast" });
  expect(within(group).getByRole("radio", { name: value === 1 ? "Off" : "Custom" })).toBeChecked();
  if (value !== 1) expect(screen.getByRole("spinbutton", { name: "Contrast target" })).toHaveValue(value);
});

// S-SE-3
test("missing shells remain visible and selected with accessible warning; probe once", async () => {
  const api = new FakeApi();
  api.availableShells = { windows_powershell: true, powershell7: false, git_bash: false, cmd: true };
  api.seed.settings.terminal = { ...api.seed.settings.terminal, shell: { kind: "git_bash" } };
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const shell = await screen.findByLabelText("Default shell");
  await waitFor(() => expect(screen.getByRole("option", { name: "Git Bash" })).toBeDisabled());
  expect(shell).toHaveValue("git_bash");
  const warning = screen.getByText("Not installed. Install Git Bash to use it.");
  expect(warning).toHaveAttribute("role", "status");
  expect(warning).toHaveClass("terminal-shell-warning");
  expect(screen.getByRole("option", { name: "Git Bash" })).toHaveAttribute("aria-describedby", warning.id);
  await user.selectOptions(shell, "auto");
  expect(await screen.findByText("Auto uses Windows PowerShell now and switches to PowerShell 7+ when installed.")).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: "PowerShell 7+" })).toBeDisabled();
  await user.click(screen.getByRole("link", { name: "Download PowerShell 7+" }));
  expect(api.calls.find(c => c.name === "openUrl")?.args).toEqual(["https://github.com/PowerShell/PowerShell/releases/latest"]);
  expect(api.calls.filter(c => c.name === "terminalAvailableShells")).toHaveLength(1);
});

// S-SE-3
test("a failed shell probe leaves every choice enabled", async () => {
  const api = new FakeApi();
  api.failNext("terminalAvailableShells", "probe failed");
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  await screen.findByLabelText("Default shell");
  await waitFor(() => expect(api.calls.some(c => c.name === "terminalAvailableShells")).toBe(true));
  for (const option of screen.getAllByRole("option")) expect(option).not.toBeDisabled();
});

// S-SE-3
test("shell choices stay enabled while pending; all missing executables get hints without writes", async () => {
  const api = new FakeApi();
  let resolve!: (shells: AvailableShells) => void;
  const probe = vitest.spyOn(api, "terminalAvailableShells").mockReturnValue(new Promise(done => { resolve = done; }));
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const select = await screen.findByLabelText("Default shell");
  for (const option of within(select).getAllByRole("option")) expect(option).not.toBeDisabled();
  await act(async () => resolve({ windows_powershell: false, powershell7: false, git_bash: false, cmd: false }));
  for (const name of ["Git Bash", "Command Prompt"]) {
    const option = within(select).getByRole("option", { name });
    expect(option).toBeDisabled();
    expect(option).toHaveAccessibleDescription(`Not installed. Install ${name} to use it.`);
  }
  for (const name of ["Windows PowerShell", "PowerShell 7+"]) expect(screen.getByRole("radio", { name })).toBeDisabled();
  expect(select).toHaveValue("auto");
  expect(probe).toHaveBeenCalledTimes(1);
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
});

// S-SE-3
test.each(["auto", "windows_power_shell", "power_shell7"] as const)("shell family stays PowerShell for saved %s and preserves its version", async kind => {
  const api = new FakeApi();
  api.seed.settings.terminal.shell = { kind };
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const select = await screen.findByLabelText("Default shell");
  expect(within(select).getAllByRole("option").map(option => option.textContent)).toEqual(["PowerShell", "Command Prompt", "Git Bash", "Custom"]);
  expect(select).toHaveValue("auto");
  await user.selectOptions(select, "auto");
  expect(api.seed.settings.terminal.shell).toEqual({ kind });
  const versions = screen.getByRole("radiogroup", { name: "PowerShell version" });
  expect(versions).toBeVisible();
  expect(within(versions).getAllByRole("radio").map(option => option.textContent)).toEqual(["Auto", "Windows PowerShell", "PowerShell 7+"]);
  await user.selectOptions(select, "cmd");
  await waitFor(() => expect(api.seed.settings.terminal.shell).toEqual({ kind: "cmd" }));
  expect(screen.queryByRole("radiogroup", { name: "PowerShell version" })).not.toBeInTheDocument();
  await user.selectOptions(select, "auto");
  await waitFor(() => expect(api.seed.settings.terminal.shell).toEqual({ kind: "auto" }));
});

// S-SE-3
test("a missing saved PowerShell version remains selected without saving during the probe", async () => {
  const api = new FakeApi();
  api.seed.settings.terminal.shell = { kind: "power_shell7" };
  api.availableShells = { windows_powershell: true, powershell7: false, git_bash: true, cmd: true };
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const version = await screen.findByRole("radio", { name: "PowerShell 7+" });
  await waitFor(() => expect(version).toBeDisabled());
  expect(version).toHaveAttribute("aria-checked", "true");
  expect(screen.getByLabelText("Default shell")).toHaveValue("auto");
  expect(api.seed.settings.terminal.shell).toEqual({ kind: "power_shell7" });
  expect(api.calls.some(call => call.name === "settingsSet")).toBe(false);
});

// S-SE-3
test("PowerShell segments save the existing shell contract and hide for other shells", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await user.click(await screen.findByRole("radio", { name: "PowerShell 7+" }));
  await waitFor(() => expect(api.seed.settings.terminal.shell).toEqual({ kind: "power_shell7" }));
  await user.click(screen.getByRole("radio", { name: "Windows PowerShell" }));
  await waitFor(() => expect(api.seed.settings.terminal.shell).toEqual({ kind: "windows_power_shell" }));
  await user.selectOptions(screen.getByLabelText("Default shell"), "cmd");
  await waitFor(() => expect(screen.queryByRole("radiogroup", { name: "PowerShell version" })).toBeNull());
});

// S-SE-3
test("proxy preserves every Rust scheme, case and trailing slash without UI rejection", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="advanced" />);
  const input = await screen.findByLabelText("Proxy URL");
  for (const scheme of ["http", "https", "socks", "socks4", "socks5", "socks5h"]) {
    const url = `${scheme.toUpperCase()}://localhost:1080/`;
    fireEvent.change(input, { target: { value: url } });
    fireEvent.blur(input);
    await waitFor(() => expect(api.seed.settings.network.proxy_url).toBe(url));
  }
});

// S-SE-3
test.each(["en", "vi"] as const)("proxy Rust validation errors are localized in %s", async language => {
  setLanguage(language);
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="advanced" />, api);
  const input = await screen.findByLabelText(language === "en" ? "Proxy URL" : "Địa chỉ proxy");
  api.failNext("settingsSet", "network.proxy_url must use http, https, socks, socks4, socks5 or socks5h://host[:port] (optional trailing /; no credentials, path, query or fragment)");
  await user.type(input, "ftp://host{Enter}");
  const alert = await screen.findByRole("alert");
  expect(within(alert).getByText(/^network\.proxy_url/)).not.toBeVisible();
  expect(alert).toHaveTextContent("socks5h");
  expect(alert).toHaveTextContent(language === "en" ? "Proxy URL must use" : "Địa chỉ proxy phải dùng");
});

// S-SE-3
test.each(["en", "vi"] as const)("proxy length errors are localized for URL and bypass in %s", async language => {
  setLanguage(language);
  const api = new FakeApi();
  renderWithApi(<SettingsPage initialSection="advanced" />, api);
  for (const label of language === "en" ? ["Proxy URL", "Proxy bypass rules"] : ["Địa chỉ proxy", "Danh sách bỏ qua proxy"]) {
    const input = await screen.findByLabelText(label);
    const saved = structuredClone(api.seed.settings.network);
    api.failNext("settingsSet", "network proxy values must be <= 4096 characters");
    const value = "https://" + "a".repeat(4089);
    fireEvent.change(input, { target: { value } });
    fireEvent.blur(input);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(language === "en" ? "Proxy values must be at most 4096 characters." : "Giá trị proxy không được vượt quá 4096 ký tự.");
    expect(within(alert).getByText(/^network proxy values/)).not.toBeVisible();
    expect(input).toHaveValue(value);
    expect(api.seed.settings.network).toEqual(saved);
    // A later successful save clears this row's error before checking the next field.
    fireEvent.change(input, { target: { value: "https://host" } });
    fireEvent.blur(input);
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  }
});

// S-SE-3
test("stopping all terminals focuses Refresh after the pending list refresh finishes", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-sleep", 80, 24, () => {});
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const opener = await screen.findByRole("button", { name: /all/ });
  await waitFor(() => expect(opener).toBeEnabled());
  await user.click(opener);
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  api.ptyList = async () => { await pending; return []; };
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: /all/ }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  const refresh = screen.getByRole("button", { name: "Refresh terminals" });
  expect(refresh).toBeDisabled();
  await act(async () => release());
  await waitFor(() => expect(refresh).toHaveFocus());
  expect(refresh).toBeEnabled();
  expect(opener).toBeDisabled();
});

// S-SE-3
test.each([0, 1, 2])("stop all copy counts terminals and explains session behavior (%s)", n => {
  const behavior = "Terminal sessions go to sleep; Agent chats keep running.";
  expect(t("settings.t.killAll")).toBe("Stop all terminals");
  expect(t("settings.t.killAllDescription", { n })).toBe(`This stops ${n} ${n === 1 ? "terminal" : "terminals"}. ${behavior}`);
  expect(t("settings.t.stopped", { n })).toBe(`${n} ${n === 1 ? "terminal" : "terminals"} stopped`);
  setLanguage("vi");
  expect(t("settings.t.killAll")).toBe("Dừng tất cả terminal");
  expect(t("settings.t.killAllDescription", { n })).toBe(`Thao tác này dừng ${n} terminal. Các phiên terminal chuyển sang ngủ; các cuộc trò chuyện Agent vẫn tiếp tục chạy.`);
  expect(t("settings.t.stopped", { n })).toBe(`Đã dừng ${n} terminal`);
});

// S-SE-3
test("kill all requires confirmation with count, allows cancel and refreshes with stopped count", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-run", 80, 24, () => {});
  await api.ptyOpen("standalone", 80, 24, () => {});
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const kill = await screen.findByRole("button", { name: "Stop all terminals" });
  await waitFor(() => expect(kill).toBeEnabled());
  expect(kill).toHaveClass("btn-destructive");
  expect(kill.querySelector("svg")).not.toBeNull();
  await user.click(kill);
  let dialog = await screen.findByRole("alertdialog");
  expect(dialog).toHaveTextContent("This stops 2 terminals");
  expect(api.calls.some(c => c.name === "ptyKillAll")).toBe(false);
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(await api.ptyList()).toHaveLength(2);
  await user.click(kill);
  dialog = await screen.findByRole("alertdialog");
  // The list may change after confirmation opens; report what the backend actually stopped.
  await api.ptyKill("standalone");
  await user.click(within(dialog).getByRole("button", { name: "Stop all terminals" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(screen.getByText("1 terminal stopped")).toHaveAttribute("role", "status");
  expect(screen.queryByRole("table", { name: "Running terminals" })).toBeNull();
  expect(kill).toBeDisabled();
});

// S-SE-3
test("running terminal rows show program and the known session title including auxiliary shells", async () => {
  const api = new FakeApi();
  api.ptyList = async () => [{ id: "s-run:shell", title: "pwsh.exe", pid: 42, started_at: "2026-11-19T00:00:00Z", hosted: false, unjobbed: false, history_error: false }];
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  act(() => useSessions.getState().upsert({ ...api.sessions.find(s => s.id === "s-run")!, title: "Fix build" }));
  expect(await screen.findByRole("cell", { name: "pwsh.exe · Fix build" })).toBeInTheDocument();
});

// S-SE-3
test("kill all failure keeps sessions and reports the error", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-run", 80, 24, () => {});
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const kill = await screen.findByRole("button", { name: "Stop all terminals" });
  await waitFor(() => expect(kill).toBeEnabled());
  api.failNext("ptyKillAll", "Cannot stop sessions");
  await user.click(kill);
  await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Stop all terminals" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Cannot stop sessions");
  expect(await api.ptyList()).toHaveLength(1);
});
test("m34_stop_all_local_is_explicit_and_counted", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-run", 80, 24, () => {});
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const local = await screen.findByRole("button", { name: "Stop local terminals" });
  await waitFor(() => expect(local).toBeEnabled());
  await user.click(local);
  const dialog = screen.getByRole("alertdialog");
  expect(dialog).toHaveTextContent(api.sessions.find(s => s.id === "s-run")!.title);
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(api.calls.filter(call => call.name === "hostStopAllLocal")).toHaveLength(0);
  await user.click(local);
  await api.ptyOpen("new-local", 80, 24, () => {});
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Stop local terminals" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect((await api.ptyList()).map(info => info.id)).toEqual(["new-local"]);
});
test("m34_partial_local_stop_retains_same_keys_for_retry", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-run", 80, 24, () => {});
  const stop = vitest.spyOn(api, "hostStopAllLocal").mockResolvedValueOnce(0);
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const button = await screen.findByRole("button", { name: "Stop local terminals" });
  await waitFor(() => expect(button).toBeEnabled());
  await user.click(button);
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Stop local terminals" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Some terminals could not be confirmed stopped");
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Stop local terminals" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(stop.mock.calls).toEqual([[['s-run']], [['s-run']]]);
});

// S-SE-3
test("terminal groups, whole-block writes and scrollback preset", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  for (const name of ["Typography", "Cursor", "Scrolling", "Clipboard and mouse", "Colours", "Shell", "Running terminals", "Limits"]) {
    expect(await screen.findByRole("heading", { name })).toBeInTheDocument();
  }
  const original = structuredClone(api.seed.settings.terminal);
  await user.selectOptions(screen.getByLabelText("Scrollback preset"), "25000");
  await waitFor(() => expect(api.seed.settings.terminal.scrollback).toBe(25000));
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)?.args).toEqual([{ terminal: { ...original, scrollback: 25000 } }]);
  expect(screen.queryByLabelText("Scrollback lines")).not.toBeInTheDocument();
});

// S-SE-3
test("rejected terminal value shows row error and retains old control and block value", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const size = await screen.findByLabelText("Font size");
  api.failNext("settingsSet", "Font size must be between 10 and 24");
  await user.clear(size);
  await user.type(size, "99{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Font size must be between 10 and 24");
  expect(api.seed.settings.terminal.font_size).toBe(13);
  expect(screen.getByLabelText("Font size")).toHaveValue(13);
});

// S-SE-3
test("running terminal table refreshes and kills a fake terminal", async () => {
  const api = new FakeApi();
  await api.ptyOpen("s-sleep", 80, 24, () => {});
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  expect(await screen.findByRole("cell", { name: "Dò lỗi bằng terminal" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /Stop Dò lỗi/ }));
  await waitFor(() => expect(screen.queryByRole("cell", { name: "Dò lỗi bằng terminal" })).toBeNull());
  expect(api.calls.some(c => c.name === "ptyKill" && c.args[0] === "s-sleep")).toBe(true);
  await user.click(screen.getByRole("button", { name: "Refresh terminals" }));
  expect(api.calls.filter(c => c.name === "ptyList").length).toBeGreaterThan(1);
});

// S-SE-3
test("launch contribution appears in Agents; env preserves equals and other agent settings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  const claude = await screen.findByRole("region", { name: "Claude Code" });
  const env = within(claude).getByLabelText("Environment variables");
  await user.type(env, "TOKEN=a=b{Shift>}{Enter}{/Shift}EMPTY=");
  await user.tab();
  await waitFor(() => expect(api.seed.settings.agents_launch.claude.env).toEqual([["TOKEN", "a=b"], ["EMPTY", ""]]));
  expect(api.seed.settings.agents_launch.codex).toEqual({ args: "", env: [] });
  await user.click(screen.getByRole("switch", { name: "Trust workspace" }));
  expect(api.seed.settings.agents_launch.trust_workspace).toBe(false);
});

// S-SE-3
test.each(["Claude Code", "Codex"])("invalid_env_retains_draft_and_saves_correction (%s)", async agent => {
  const api = new FakeApi();
  api.seed.settings.agents_launch = {
    claude: { args: "--verbose", env: [["KEPT", "claude"]] },
    codex: { args: "--quiet", env: [["KEPT", "codex"]] },
    trust_workspace: false,
  };
  const saved = structuredClone(api.seed.settings.agents_launch);
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const card = await screen.findByRole("region", { name: agent });
  const env = within(card).getByLabelText("Environment variables");
  await user.clear(env);
  await user.type(env, "BROKEN{Shift>}{Enter}{/Shift}TOKEN=a=b{Shift>}{Enter}{/Shift}EMPTY={Enter}");
  expect(await within(card).findByRole("alert")).toHaveTextContent(t("settings.t.envInvalid"));
  expect(env).toHaveValue("BROKEN\nTOKEN=a=b\nEMPTY=");
  expect(api.seed.settings.agents_launch).toEqual(saved);
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
  await user.clear(env);
  await user.type(env, "TOKEN=a=b{Shift>}{Enter}{/Shift}EMPTY={Enter}");
  const key = agent === "Claude Code" ? "claude" : "codex";
  await waitFor(() => expect(api.seed.settings.agents_launch).toEqual({
    ...saved, [key]: { ...saved[key], env: [["TOKEN", "a=b"], ["EMPTY", ""]] },
  }));
  await waitFor(() => expect(within(card).queryByRole("alert")).toBeNull());
  expect(env).toHaveValue("TOKEN=a=b\nEMPTY=");
});

// S-SE-3
test("env_ipc_refusal_retains_draft_and_retry_saves", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  const saved = structuredClone(api.seed.settings.agents_launch);
  const card = await screen.findByRole("region", { name: "Claude Code" });
  const env = within(card).getByLabelText("Environment variables");
  let refuse!: (reason: Error) => void;
  const save = vitest.spyOn(api, "settingsSet").mockReturnValueOnce(new Promise((_, reject) => { refuse = reject; }));
  await user.type(env, "TOKEN=a=b{Shift>}{Enter}{/Shift}EMPTY={Enter}");
  try {
    await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
    expect(env).not.toBeDisabled();
    expect(env).toHaveAttribute("readonly");
    expect(env).toHaveAttribute("aria-busy", "true");
    expect(env).toHaveFocus();
    await user.keyboard("x{Enter}");
    expect(env).toHaveValue("TOKEN=a=b\nEMPTY=");
    expect(save).toHaveBeenCalledTimes(1);
  } finally {
    await act(async () => { refuse(new Error("Env save refused")); });
  }
  expect(await within(card).findByRole("alert")).toHaveTextContent("Env save refused");
  expect(env).toHaveValue("TOKEN=a=b\nEMPTY=");
  expect(api.seed.settings.agents_launch).toEqual(saved);
  await waitFor(() => expect(env).toBeEnabled());
  expect(env).not.toHaveAttribute("readonly");
  expect(env).toHaveAttribute("aria-busy", "false");
  expect(env).toHaveFocus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.agents_launch).toEqual({
    ...saved, claude: { ...saved.claude, env: [["TOKEN", "a=b"], ["EMPTY", ""]] },
  }));
  await waitFor(() => expect(within(card).queryByRole("alert")).toBeNull());
  expect(env).toHaveValue("TOKEN=a=b\nEMPTY=");
});

// S-SE-3
test("proxy pending save keeps focus and retries the refused draft with Enter", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="advanced" />);
  const saved = structuredClone(api.seed.settings.network);
  const proxy = await screen.findByLabelText("Proxy URL");
  let refuse!: (reason: Error) => void;
  const save = vitest.spyOn(api, "settingsSet").mockReturnValueOnce(new Promise((_, reject) => { refuse = reject; }));
  await user.type(proxy, "socks5://localhost:1080{Enter}");
  try {
    await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
    expect(proxy).not.toBeDisabled();
    expect(proxy).toHaveAttribute("readonly");
    expect(proxy).toHaveAttribute("aria-busy", "true");
    expect(proxy).toHaveFocus();
    await user.keyboard("x{Enter}");
    expect(proxy).toHaveValue("socks5://localhost:1080");
    expect(save).toHaveBeenCalledTimes(1);
  } finally {
    await act(async () => { refuse(new Error("Proxy save refused")); });
  }
  expect(await screen.findByRole("alert")).toHaveTextContent("Proxy save refused");
  expect(proxy).toHaveValue("socks5://localhost:1080");
  expect(api.seed.settings.network).toEqual(saved);
  expect(proxy).not.toHaveAttribute("readonly");
  expect(proxy).toHaveAttribute("aria-busy", "false");
  expect(proxy).toHaveFocus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.network).toEqual({ ...saved, proxy_url: "socks5://localhost:1080" }));
  expect(save).toHaveBeenCalledTimes(2);
  expect(save.mock.calls[1]).toEqual([{ network: { ...saved, proxy_url: "socks5://localhost:1080" } }]);
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-SE-3
test("proxy writes network wholesale, keeps refused draft inline and clears to null", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="advanced" />);
  const proxy = await screen.findByLabelText("Proxy URL");
  await user.type(proxy, "socks5://localhost:1080{Enter}");
  await waitFor(() => expect(api.seed.settings.network.proxy_url).toBe("socks5://localhost:1080"));
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)?.args).toEqual([{ network: { proxy_url: "socks5://localhost:1080", proxy_bypass: null } }]);
  api.failNext("settingsSet", "Invalid proxy URL");
  await user.clear(proxy);
  await user.type(proxy, "bad{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Invalid proxy URL");
  expect(proxy).toHaveValue("bad");
  expect(api.seed.settings.network.proxy_url).toBe("socks5://localhost:1080");
  await user.clear(proxy);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.network.proxy_url).toBeNull());
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-SE-3
test("custom scrollback, shell and colours retain the rest of the block", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const preset = await screen.findByLabelText("Scrollback preset");
  await user.selectOptions(preset, "custom");
  expect(preset).toHaveValue("custom");
  await user.clear(screen.getByLabelText("Scrollback lines"));
  await user.type(screen.getByLabelText("Scrollback lines"), "12345{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.scrollback).toBe(12345));
  await user.selectOptions(screen.getByLabelText("Default shell"), "custom");
  await user.type(screen.getByLabelText("Custom shell path"), "C:\\shell.exe{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.shell).toEqual({ kind: "custom", path: "C:\\shell.exe" }));
  await user.click(screen.getByRole("button", { name: "Colour overrides" }));
  const colour = screen.getByLabelText("Red", { selector: "input:not([type=color])" });
  expect(colour).toHaveValue("#f26d6d");
  await user.clear(colour);
  await user.type(colour, "#112233{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.color_overrides.red).toBe("#112233"));
  expect(api.seed.settings.terminal.scrollback).toBe(12345);
  expect(api.seed.settings.terminal.font_size).toBe(13);
});

// S-SE-3
test("scrollback custom input shares the preset row and disappears for presets", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const preset = await screen.findByLabelText("Scrollback preset");
  expect(screen.queryByRole("spinbutton", { name: "Scrollback lines" })).not.toBeInTheDocument();
  await user.selectOptions(preset, "custom");
  const custom = screen.getByRole("spinbutton", { name: "Scrollback lines" });
  expect(custom.closest("[data-settings-row]")).toBe(preset.closest("[data-settings-row]"));
  expect(within(preset.closest("[data-settings-row]") as HTMLElement).getByText("lines", { exact: true })).toBeInTheDocument();
  await user.selectOptions(preset, "5000");
  await waitFor(() => expect(preset).toHaveValue("5000"));
  expect(screen.queryByRole("spinbutton", { name: "Scrollback lines" })).not.toBeInTheDocument();
});

// S-SE-3
test("stored custom scrollback and shell are shown on first render", async () => {
  const api = new FakeApi();
  api.seed.settings.terminal = { ...api.seed.settings.terminal, scrollback: 12345, shell: { kind: "custom", path: "C:\\shell.exe" } };
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  expect(await screen.findByLabelText("Scrollback preset")).toHaveValue("custom");
  expect(screen.getByLabelText("Scrollback lines")).toHaveValue(12345);
  expect(screen.getByLabelText("Custom shell path")).toHaveValue("C:\\shell.exe");
});

// S-SE-3
test("custom shell path only appears for the custom shell choice", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const shell = await screen.findByLabelText("Default shell");
  expect(screen.queryByLabelText("Custom shell path")).not.toBeInTheDocument();
  await user.selectOptions(shell, "custom");
  expect(screen.getByLabelText("Custom shell path")).toBeEnabled();
  await user.selectOptions(shell, "cmd");
  await waitFor(() => expect(api.seed.settings.terminal.shell).toEqual({ kind: "cmd" }));
  expect(screen.queryByLabelText("Custom shell path")).not.toBeInTheDocument();
});

// S-SE-3
test("colour editor uses Disclosure and reset only for existing overrides", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText("Default shell");
  expect(screen.queryByRole("button", { name: /Reset/ })).not.toBeInTheDocument();
  const edit = screen.getByRole("button", { name: "Colour overrides" });
  expect(edit).toHaveClass("settings-disclosure-toggle");
  expect(edit.closest("[data-settings-section]")).toHaveAttribute("data-settings-section", "terminal.color_overrides");
  expect(edit).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("textbox", { name: "Red" })).not.toBeInTheDocument();
  await user.click(edit);
  expect(edit).toHaveAttribute("aria-expanded", "true");
  const colour = screen.getByRole("textbox", { name: "Red" });
  await user.clear(colour);
  await user.type(colour, "#112233{Enter}");
  const reset = await screen.findByRole("button", { name: "Reset" });
  expect(reset.closest(".settings-disclosure")).toBe(edit.closest(".settings-disclosure"));
  expect(reset).toHaveClass("btn", "btn-outline", "btn-sm");
  await user.click(reset);
  await waitFor(() => expect(api.seed.settings.terminal.color_overrides).toEqual({}));
  expect(screen.queryByRole("button", { name: "Reset" })).not.toBeInTheDocument();
  await user.click(edit);
  expect(screen.queryByRole("textbox", { name: "Red" })).not.toBeInTheDocument();
  fireEvent(colour, new CustomEvent("settings-target-reveal", { bubbles: true }));
  expect(screen.getByRole("textbox", { name: "Red" })).toBeVisible();
});

// S-SE-3
test.each(["en", "vi"] as const)("every terminal search entry renders its description (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.terminal = { ...api.seed.settings.terminal, scrollback: 12345, shell: { kind: "custom", path: "C:\\shell.exe" } };
  const { container, user } = renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const copy = language === "en" ? en : vi;
  await screen.findByLabelText(copy["settings.t.shell"]);
  await user.click(screen.getByRole("button", { name: copy["settings.t.color_overrides"] }));
  // Colour descriptions live in the disclosure; running-process descriptions live in the group heading.
  for (const entry of terminalEntries.filter(e => !e.id.startsWith("terminal.color."))) {
    // Check the custom path first, then reveal the mutually exclusive version row.
    if (entry.id === "terminal.powershell_version") {
      await user.selectOptions(screen.getByLabelText(copy["settings.t.shell"]), "auto");
      await screen.findByRole("radiogroup", { name: copy["settings.t.powerShellVersion"] });
    }
    expect(entry.descKey, entry.id).toBeTruthy();
    const row = container.querySelector(`[data-row="${entry.id}"]`);
    expect(row, entry.id).not.toBeNull();
    const description = (entry.id === "terminal.running" ? row?.closest(".settings-group")?.querySelector(".settings-group-heading") : row)?.querySelector(".settings-description");
    expect(description, entry.id).toBeVisible();
    expect(description, entry.id).toHaveTextContent(copy[entry.descKey as keyof typeof copy]);
  }
});

// S-SE-3
test("font weights use selects and numeric controls expose steps and units", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const weight = await screen.findByRole("combobox", { name: "Font weight" });
  expect(within(weight).getAllByRole("option").map(option => option.getAttribute("value"))).toEqual(["100", "200", "300", "400", "500", "600", "700", "800", "900"]);
  await user.selectOptions(weight, "500");
  await waitFor(() => expect(api.seed.settings.terminal.font_weight).toBe(500));
  expect(screen.getByRole("combobox", { name: "Bold font weight" })).toBeInTheDocument();
  const height = screen.getByLabelText("Line height");
  expect(height).toHaveAttribute("step", "0.1");
  expect(height).toHaveAttribute("min", "1");
  expect(height).toHaveAttribute("max", "3");
  await user.clear(height);
  await user.type(height, "1.4{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.line_height).toBe(1.4));
  for (const label of ["Scroll sensitivity", "Fast scroll sensitivity"]) expect(screen.getByLabelText(label)).toHaveAttribute("step", "0.1");
  for (const label of ["Horizontal padding", "Vertical padding"]) {
    expect(within(screen.getByLabelText(label).closest("[data-settings-row]") as HTMLElement).getByText("px")).toBeInTheDocument();
  }
});

// S-SE-3
test.each(["en", "vi"] as const)("launch descriptions refer to the next agent start (%s)", async language => {
  setLanguage(language);
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByRole("heading", { name: language === "en" ? "All agents" : "Mọi agent" });
  // The trust switch is not applied yet, so its hint says that instead (M22-T01s).
  for (const row of container.querySelectorAll(".terminal-launch [data-settings-row]:not([data-row='agents_launch.trust_workspace'])")) {
    expect(row.querySelector(".settings-description")).toHaveTextContent(language === "en" ? "Applies from the next agent start" : "Áp dụng từ lần khởi chạy agent tiếp theo");
  }
  expect(container.querySelector("[data-row='agents_launch.trust_workspace'] .settings-description")).toHaveTextContent(language === "en" ? "Not applied yet" : "Chưa được áp dụng");
  for (const editor of container.querySelectorAll(".terminal-launch textarea")) expect(editor).toHaveAttribute("rows", "3");
});

// S-SE-3
test("T search rows have matching English and Vietnamese copy and stable control widths (C1)", () => {
  expect(Object.keys(en).filter(key => !key.endsWith(".one")).sort()).toEqual(Object.keys(vi).sort());
  for (const entry of terminalEntries) {
    expect(en).toHaveProperty(entry.titleKey);
    expect(vi).toHaveProperty(entry.titleKey);
    expect(entry.keywords?.some(word => /[à-ỹ]/.test(word))).toBe(true);
  }
  expect(css).not.toMatch(/\.terminal-(?:settings|launch|network) \.settings-control\s*[,\{]/);
  expect(css).not.toMatch(/\.settings-description[^}]*text-overflow:\s*ellipsis/s);
  expect(css).not.toMatch(/\.settings-field[^}]*flex-wrap:\s*wrap/s);
  expect(settingsCss).toMatch(/\.settings-control\s*\{[^}]*width: 270px/s);
  expect(settingsCss).not.toMatch(/\.settings-control\s*\{[^}]*width: (?:240|280)px/);
  expect(css).toMatch(/\.terminal-colour-grid[^}]*grid-template-columns: repeat\(2, minmax\(0, 1fr\)\)[^}]*column-gap: (?:32px|var\(--space-8\))/s);
  expect(css).toMatch(/@media \(max-width: 62\.5rem\)[\s\S]*\.terminal-colour-grid[^}]*grid-template-columns: minmax\(0, 1fr\)/);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(Object.values(vi).join(" ")).not.toContain("Orca");
});

// S-SE-3
test.each(["en", "vi"] as const)("colour cells are normal rows and search reveals the colour disclosure (%s)", async language => {
  setLanguage(language);
  const copy = language === "en" ? en : vi;
  const { container, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText(copy["settings.t.shell"]);
  const toggle = screen.queryByRole("button", { name: copy["settings.t.color_overrides"] });
  expect(toggle).toBeInTheDocument();
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  await user.type(screen.getByRole("combobox", { name: language === "en" ? "Search settings" : "Tìm cài đặt" }), copy["settings.t.color_overrides"]);
  await user.click(await screen.findByRole("option", { name: new RegExp(copy["settings.t.color_overrides"]) }));
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(container.querySelector('[data-settings-section="terminal.color_overrides"]')).toHaveClass("settings-target-highlight");
  const rows = container.querySelectorAll(".terminal-colour-grid [data-settings-row]");
  expect(rows).toHaveLength(colourSlots.length);
  for (const row of rows) {
    expect(row.querySelectorAll('input[type="color"]')).toHaveLength(1);
    expect(within(row as HTMLElement).getAllByRole("textbox")).toHaveLength(1);
    expect(row.querySelector(".settings-description")).toBeNull();
  }
});

// S-SE-3
test("a colour error forces the disclosure open until a successful retry", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText("Default shell");
  const toggle = screen.queryByRole("button", { name: "Colour overrides" });
  expect(toggle).toBeInTheDocument();
  await user.click(toggle!);
  api.failNext("settingsSet", "Colour could not be saved");
  fireEvent.change(screen.getByLabelText("Red", { selector: 'input[type="color"]' }), { target: { value: "#112233" } });
  expect(await screen.findByRole("alert")).toHaveTextContent("Colour could not be saved");
  expect(toggle).toBeDisabled();
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByRole("textbox", { name: "Red" })).toBeVisible();
  fireEvent.change(screen.getByLabelText("Red", { selector: 'input[type="color"]' }), { target: { value: "#223344" } });
  await waitFor(() => expect(toggle).toBeEnabled());
  expect(api.seed.settings.terminal.color_overrides.red).toBe("#223344");
  await user.click(toggle!);
  expect(toggle).toHaveAttribute("aria-expanded", "false");
});

// S-SE-3
test("a deep link opens the colour overrides disclosure", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText("Default shell");
  act(() => useUi.getState().openSettingsTarget({ pane: "terminal", sectionId: "terminal.color_overrides" }));
  expect(screen.queryByRole("button", { name: "Colour overrides", expanded: true })).toBeInTheDocument();
  expect(container.querySelector('[data-settings-section="terminal.color_overrides"]')).toHaveClass("settings-target-highlight");
  expect(screen.getByRole("textbox", { name: "Red" })).toBeVisible();
});

// S-SE-3
test("empty running terminals have only a status line and their description in the heading", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const status = await screen.findByRole("status");
  expect(status).toHaveTextContent(en["settings.t.empty"]);
  expect(status).toHaveClass("settings-description", "settings-empty");
  const running = container.querySelector('[data-row="terminal.running"]')!;
  expect(running.querySelector("table")).toBeNull();
  expect(running).toHaveAttribute("data-settings-section", "terminal.running");
  expect(running).toHaveAttribute("data-settings-search-title", "Running terminals");
  expect(running).not.toHaveTextContent(en["settings.t.runningDescription"]);
  expect(running.closest(".settings-group")?.querySelector(".settings-group-heading")).toHaveTextContent(en["settings.t.runningDescription"]);
});

// S-SE-3 (terminal.4)
test("GPU rendering is an Auto / On / Off row that saves the whole terminal block and answers the arrow keys", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  const group = await screen.findByRole("radiogroup", { name: "GPU rendering" });
  const row = group.closest("[data-settings-row]") as HTMLElement;
  expect(row).toHaveAttribute("data-row", "terminal.gpu");
  expect(within(group).getAllByRole("radio").map(radio => radio.textContent)).toEqual(["Auto", "On", "Off"]);
  expect(within(group).getByRole("radio", { name: "Auto" })).toBeChecked();
  expect(row.querySelector(".settings-description")).toHaveTextContent("Auto uses the GPU when available, and the standard renderer in high contrast.");
  const before = structuredClone(api.seed.settings.terminal);
  await user.click(within(group).getByRole("radio", { name: "Off" }));
  await waitFor(() => expect(api.seed.settings.terminal.gpu).toBe("off"));
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)?.args).toEqual([{ terminal: { ...before, gpu: "off" } }]);
  expect(within(group).getByRole("radio", { name: "Off" })).toBeChecked();
  // the group is one tab stop; the arrow keys move the choice and the focus, and the choice is saved
  within(group).getByRole("radio", { name: "Off" }).focus();
  await user.keyboard("{ArrowLeft}");
  await waitFor(() => expect(api.seed.settings.terminal.gpu).toBe("on"));
  expect(within(group).getByRole("radio", { name: "On" })).toHaveFocus();
});

// S-SE-3 (terminal.4)
test.each(["en", "vi"] as const)("the GPU row is a search entry that reveals the row (%s)", async language => {
  setLanguage(language);
  const copy = language === "en" ? en : vi;
  expect(terminalEntries.find(entry => entry.id === "terminal.gpu")).toMatchObject({ titleKey: "settings.t.gpu", descKey: "settings.t.gpuDescription" });
  const { container, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText(copy["settings.t.shell"]);
  await user.type(screen.getByRole("combobox", { name: language === "en" ? "Search settings" : "Tìm cài đặt" }), "GPU");
  await user.click(await screen.findByRole("option", { name: new RegExp(copy["settings.t.gpu"]) }));
  expect(container.querySelector('[data-settings-section="terminal.gpu"]')).toHaveClass("settings-target-highlight");
  expect(within(container.querySelector('[data-row="terminal.gpu"]') as HTMLElement).getAllByRole("radio").map(radio => radio.textContent))
    .toEqual([copy["settings.t.gpu.auto"], copy["settings.t.gpu.on"], copy["settings.t.gpu.off"]]);
  // Auto does not use the GPU in Windows high contrast, and the row says so in both languages
  expect(container.querySelector('[data-row="terminal.gpu"] .settings-description')).toHaveTextContent(
    language === "en" ? "and the standard renderer in high contrast" : "và dùng bộ kết xuất chuẩn khi bật tương phản cao",
  );
});
// S-SE-3: browser range margins must not offset the shared control edge.
test("custom contrast slider uses the shared settings range margin reset", () => {
  expect(settingsCss.match(/\.settings-control input\[type="range"\]\s*\{[^}]*\}/g)).toEqual([
    expect.stringMatching(/\bmargin:\s*0\s*;/),
  ]);
});

// S-SE-3: expanding Custom must keep the label and segmented control at the row top.
test("minimum contrast alone is top-aligned", () => {
  expect(css.match(/\.settings-field\[data-row="terminal\.min_contrast"\]\s*\{[^}]*\}/)?.[0] ?? "").toMatch(/align-items:\s*flex-start\s*;/);
  expect(settingsCss.match(/\.settings-field\s*\{[^}]*\}/)?.[0]).toMatch(/align-items:\s*center\s*;/);
});

// S-SE-3: caption margins must not add to the stack's spacing step.
test("the Custom contrast stack has uniform gaps", () => {
  expect(css.match(/\.terminal-contrast\s*\{[^}]*\}/)?.[0]).toMatch(/gap:\s*var\(--space-2\)\s*;/);
  expect(css.match(/\.terminal-contrast-captions\s*\{[^}]*\}/)?.[0] ?? "").toMatch(/margin:\s*0\s*;/);
});

// S-SE-3: the same row and controls stay anchored while either preset expands.
test.each([null, 1])("contrast row keeps top alignment when switching %s to Custom", async value => {
  const api = new FakeApi();
  api.seed.settings.terminal.min_contrast = value;
  renderWithApi(<><style>{css}{settingsCss}</style><SettingsPage initialSection="terminal" /></>, api);
  const group = await screen.findByRole("radiogroup", { name: "Minimum contrast" });
  const row = group.closest('[data-row="terminal.min_contrast"]')!;
  const label = within(row as HTMLElement).getByText("Minimum contrast", { selector: "label" });
  expect(getComputedStyle(row).alignItems).toBe("flex-start");
  fireEvent.click(within(group).getByRole("radio", { name: "Custom" }));
  await screen.findByRole("slider", { name: "Contrast target" });
  expect(screen.getByRole("slider", { name: "Contrast target" }).closest("[data-row]")).toBe(row);
  expect(screen.getByRole("radiogroup", { name: "Minimum contrast" })).toBe(group);
  expect(within(row as HTMLElement).getByText("Minimum contrast", { selector: "label" })).toBe(label);
  expect(getComputedStyle(row).alignItems).toBe("flex-start");
  expect(getComputedStyle(row.querySelector(".terminal-contrast-captions")!).marginTop).toBe("0px");
});

// S-VI-16
 test("terminal_pane_has_no_attention_highlight_row", async () => {
  renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText(t("settings.t.font_family"));
  expect(screen.queryByLabelText(t("settings.t.attention_highlight"))).not.toBeInTheDocument();
  expect(terminalEntries.some(entry => entry.id === "terminal.attention_highlight")).toBe(false);
 });
