import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { terminalEntries } from "./rows";
import en from "../../../../i18n/settings/t.en";
import vi from "../../../../i18n/settings/t.vi";
import css from "./terminal-settings.css?raw";

beforeEach(() => setLanguage("en"));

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
  expect(screen.getByLabelText("Scrollback lines")).toHaveValue(25000);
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
  await user.click(screen.getByRole("button", { name: /Kill Dò lỗi/ }));
  await waitFor(() => expect(screen.queryByRole("cell", { name: "Dò lỗi bằng terminal" })).toBeNull());
  expect(api.calls.some(c => c.name === "ptyKill" && c.args[0] === "s-sleep")).toBe(true);
  await user.click(screen.getByRole("button", { name: "Refresh terminals" }));
  expect(api.calls.filter(c => c.name === "ptyList").length).toBeGreaterThan(1);
});

// S-SE-3
test("launch contribution appears in Agents; env preserves equals and other agent settings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  expect(await screen.findByRole("heading", { name: "Launch environment" })).toBeInTheDocument();
  const env = screen.getByLabelText("Claude environment");
  await user.type(env, "TOKEN=a=b{Shift>}{Enter}{/Shift}EMPTY=");
  await user.tab();
  await waitFor(() => expect(api.seed.settings.agents_launch.claude.env).toEqual([["TOKEN", "a=b"], ["EMPTY", ""]]));
  expect(api.seed.settings.agents_launch.codex).toEqual({ args: "", env: [] });
  await user.click(screen.getByRole("switch", { name: "Trust workspace" }));
  expect(api.seed.settings.agents_launch.trust_workspace).toBe(false);
});

// S-SE-3
test("proxy writes network wholesale, rejects inline and clears to null", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="advanced" />);
  const proxy = await screen.findByLabelText("Proxy URL");
  await user.type(proxy, "socks5://localhost:1080{Enter}");
  await waitFor(() => expect(api.seed.settings.network.proxy_url).toBe("socks5://localhost:1080"));
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)?.args).toEqual([{ network: { proxy_url: "socks5://localhost:1080", proxy_bypass: null } }]);
  api.failNext("settingsSet", "Invalid proxy URL");
  await user.clear(proxy);
  await user.type(proxy, "bad{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Invalid proxy URL");
  expect(proxy).toHaveValue("socks5://localhost:1080");
  await user.clear(proxy);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.network.proxy_url).toBeNull());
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
  expect(colour).toHaveValue("#cc0000");
  await user.clear(colour);
  await user.type(colour, "#112233{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.color_overrides.red).toBe("#112233"));
  expect(api.seed.settings.terminal.scrollback).toBe(12345);
  expect(api.seed.settings.terminal.font_size).toBe(13);
});

// S-SE-3
test("T search rows have matching English and Vietnamese copy and stable control widths (C1)", () => {
  expect(Object.keys(en).sort()).toEqual(Object.keys(vi).sort());
  for (const entry of terminalEntries) {
    expect(en).toHaveProperty(entry.titleKey);
    expect(vi).toHaveProperty(entry.titleKey);
    expect(entry.keywords?.some(word => /[à-ỹ]/.test(word))).toBe(true);
  }
  expect(css).toMatch(/\.terminal-settings \.settings-control[^{]*\{[^}]*width: 280px/s);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(Object.values(vi).join(" ")).not.toContain("Orca");
});
