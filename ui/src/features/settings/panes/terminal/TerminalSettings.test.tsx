import { fireEvent, screen, waitFor, within } from "@testing-library/react";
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
  await user.click(screen.getByRole("button", { name: "Edit colours" }));
  const colour = screen.getByLabelText("Red", { selector: "input:not([type=color])" });
  expect(colour).toHaveValue("#cc0000");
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
test("colour editor has one row trigger and reset only for existing overrides", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="terminal" />);
  await screen.findByLabelText("Default shell");
  expect(screen.queryByRole("button", { name: /Reset/ })).not.toBeInTheDocument();
  const edit = screen.getByRole("button", { name: "Edit colours" });
  expect(edit.closest("[data-settings-row]")).toHaveAttribute("data-row", "terminal.color_overrides");
  expect(edit).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("textbox", { name: "Red" })).not.toBeInTheDocument();
  await user.click(edit);
  expect(edit).toHaveAttribute("aria-expanded", "true");
  const colour = screen.getByRole("textbox", { name: "Red" });
  await user.clear(colour);
  await user.type(colour, "#112233{Enter}");
  const reset = await screen.findByRole("button", { name: "Reset" });
  expect(reset.closest("[data-settings-row]")).toBe(edit.closest("[data-settings-row]"));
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
  await user.click(screen.getByRole("button", { name: language === "en" ? "Edit colours" : "Chỉnh màu" }));
  // colour cells are fields inside the "Custom colours" row, which carries the description
  for (const entry of terminalEntries.filter(e => !e.id.startsWith("terminal.color."))) {
    expect(entry.descKey, entry.id).toBeTruthy();
    const row = container.querySelector(`[data-row="${entry.id}"]`);
    expect(row, entry.id).not.toBeNull();
    const description = row?.querySelector(".settings-description");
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
  await screen.findByRole("heading", { name: language === "en" ? "Launch environment" : "Môi trường khởi chạy" });
  for (const row of container.querySelectorAll(".terminal-launch [data-settings-row]")) {
    expect(row.querySelector(".settings-description")).toHaveTextContent(language === "en" ? "Applies from the next agent start" : "Áp dụng từ lần khởi động agent tiếp theo");
  }
  for (const editor of container.querySelectorAll(".terminal-launch textarea")) expect(editor).toHaveAttribute("rows", "3");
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
